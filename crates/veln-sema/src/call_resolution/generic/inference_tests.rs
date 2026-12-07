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
            assert_eq!(progress.complete, !ambiguous);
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
