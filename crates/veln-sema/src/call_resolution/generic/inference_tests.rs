use super::*;

// Exercise the shared query solver without depending on any reader's syntax
// inventory: a probe may decline to answer, but the normal query must complete.
#[test]
fn unavailable_probes_do_not_multiply_recursive_instance_queries() {
    let parsed = veln_syntax::parse(&veln_source::SourceFile::new(
        "main.veln",
        "fn step<T, U>(value: {items: Vec<T>, marker: Vec<U>}, hint: U) -> Vec<T>\n value.items\nend\n",
    ));
    assert!(parsed.diagnostics.is_empty());
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let environment = TypeEnvironment::from_module(&module);
    let signature = environment.function("step").unwrap();
    for ambiguous in [false, true] {
        let mut measurements = Vec::new();
        for depth in [6, 8, 10, 12, 14, 16, 18, 20] {
            let mut visits = 0;
            let progress = query_tree(
                depth,
                signature,
                None,
                true,
                ambiguous,
                &environment,
                &mut visits,
            );
            assert_eq!(progress.is_complete(), !ambiguous);
            assert_eq!(
                progress.instance.result,
                Type::vec(if ambiguous {
                    Type::Unknown
                } else {
                    Type::int()
                })
            );
            if let Some(previous) = measurements.last() {
                assert!(
                    visits <= previous * 2,
                    "ambiguous={ambiguous}: {measurements:?}, next={visits}"
                );
            }
            measurements.push(visits);
        }
        eprintln!("unavailable-probe queries ambiguous={ambiguous}: {measurements:?}");
    }
}

fn query_tree(
    depth: usize,
    signature: &FunctionSignature,
    expected: Option<&Type>,
    retry: bool,
    ambiguous: bool,
    environment: &TypeEnvironment,
    visits: &mut usize,
) -> InstanceProgress {
    *visits += 1;
    let mut calls = [0; 2];
    infer_instance(
        signature,
        expected,
        &environment.adts,
        retry,
        |index, param, nested_retry| {
            calls[index] += 1;
            // Only the optional independent probe is unavailable. A no-retry
            // collection pass still queries the expression once, without recursion
            // through its own completion loop.
            if retry && calls[index] == 1 {
                return None;
            }
            if index == 1 {
                return Some(Type::int());
            }
            let items = if depth == 1 {
                if ambiguous {
                    param.record_field("items").unwrap().clone()
                } else {
                    Type::vec(Type::int())
                }
            } else {
                query_tree(
                    depth - 1,
                    signature,
                    param.record_field("items"),
                    nested_retry,
                    ambiguous,
                    environment,
                    visits,
                )
                .instance
                .result
            };
            Some(Type::Record(vec![
                ("items".into(), items),
                (
                    "marker".into(),
                    param.record_field("marker").unwrap().clone(),
                ),
            ]))
        },
    )
    .expect("compatible independent bounds")
}

#[test]
fn unavailable_probe_collects_a_wider_bound_before_contextual_completion() {
    let narrow = Type::Record(vec![
        ("x".into(), Type::int()),
        ("y".into(), Type::string()),
    ]);
    let broad = Type::Record(vec![("x".into(), Type::int())]);
    for reverse in [false, true] {
        let params = if reverse {
            "b: {value: T}, a: T"
        } else {
            "a: T, b: {value: T}"
        };
        let parsed = veln_syntax::parse(&veln_source::SourceFile::new(
            "main.veln",
            format!("fn choose<T>({params}) -> T\n a\nend\n"),
        ));
        assert!(parsed.diagnostics.is_empty());
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let environment = TypeEnvironment::from_module(&module);
        let signature = environment.function("choose").unwrap();
        for expected in [None, Some(&broad), Some(&narrow)] {
            let mut visits = [0; 2];
            let progress = infer_instance(
                signature,
                expected,
                &environment.adts,
                true,
                |index, param, _| {
                    visits[index] += 1;
                    if (index == 0) == reverse {
                        if visits[index] == 1 && param.contains_unknown() {
                            return None;
                        }
                        let actual = Type::Record(vec![("value".into(), broad.clone())]);
                        // Model a reader that cannot answer under an incompatible
                        // context; the syntax or availability of a probe must not
                        // decide whether this independent lower bound is collected.
                        crate::type_relations::is_assignable_with_registry(
                            param,
                            &actual,
                            &environment.adts,
                        )
                        .then_some(actual)
                    } else {
                        Some(narrow.clone())
                    }
                },
            );
            if expected == Some(&narrow) {
                assert!(progress.is_none_or(|p| !p.is_complete()));
            } else {
                assert_widening_instance(progress, &broad, reverse);
            }
            assert!(visits.iter().all(|&count| count <= 2), "{visits:?}");
        }
    }
}

fn assert_widening_instance(progress: Option<InstanceProgress>, broad: &Type, reverse: bool) {
    let progress = progress.expect("compatible independent bounds");
    assert!(progress.is_complete());
    assert_eq!(progress.instance.result, *broad);
    let expected_params = if reverse {
        vec![
            Type::Record(vec![("value".into(), broad.clone())]),
            broad.clone(),
        ]
    } else {
        vec![
            broad.clone(),
            Type::Record(vec![("value".into(), broad.clone())]),
        ]
    };
    assert_eq!(progress.instance.params, expected_params);
}

#[test]
fn instance_admission_separates_complete_results_pending_results_and_shape_only_evidence() {
    let parsed = veln_syntax::parse(&veln_source::SourceFile::new(
        "main.veln",
        concat!(
            "fn identity<T>(value: T) -> T\n value\nend\n",
            "fn pending<T>(value: Int) -> Option<T>\n None\nend\n",
            "fn unused<T>(value: Int) -> Int\n value\nend\n",
        ),
    ));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let environment = TypeEnvironment::from_module(&module);
    for (name, actual, accepted, admission, exposed_result) in [
        (
            "identity",
            Type::int(),
            true,
            InstanceAdmission::Complete,
            Type::int(),
        ),
        (
            "pending",
            Type::int(),
            true,
            InstanceAdmission::ArgumentsAcceptedResultPending,
            Type::option(Type::Unknown),
        ),
        (
            "unused",
            Type::int(),
            true,
            InstanceAdmission::ShapeOnly,
            Type::Unknown,
        ),
        (
            "identity",
            Type::int(),
            false,
            InstanceAdmission::ShapeOnly,
            Type::Unknown,
        ),
        (
            "identity",
            Type::Unknown,
            true,
            InstanceAdmission::ShapeOnly,
            Type::Unknown,
        ),
    ] {
        let progress = infer_instance_with_evidence(
            environment.function(name).unwrap(),
            None,
            &environment.adts,
            false,
            |_, _, _| {
                Some(InstanceArgument {
                    ty: actual.clone(),
                    accepted,
                })
            },
        )
        .expect(name);
        assert_eq!(
            progress.admission, admission,
            "{name}: accepted={accepted}, actual={actual:?}"
        );
        assert_eq!(
            progress.is_complete(),
            admission == InstanceAdmission::Complete
        );
        assert_eq!(
            progress.arguments_accepted(),
            admission != InstanceAdmission::ShapeOnly
        );
        assert_eq!(progress.into_result_type(), exposed_result, "{name}");
    }
}
