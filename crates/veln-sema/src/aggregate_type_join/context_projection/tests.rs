use super::*;

#[test]
fn projection_does_not_select_ambiguous_constructor_owners() {
    let source = veln_source::SourceFile::new(
        "main.veln",
        "type Left<T>\n  Ready\n  Made(T)\nend\n\
         type Right<T>\n  Ready\n  Made(T)\nend\n",
    );
    let parsed = veln_syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let adts = AdtRegistry::from_module(&module);

    for name in ["Ready", "Made"] {
        let segments = vec![name.to_string()];
        assert!(matches!(
            adts.constructor(&segments, None, &[]),
            ConstructorLookup::Ambiguous
        ));
        assert!(projection_constructor(&adts, &segments, None, &[]).is_none());
    }
}

fn measured_record_merge(width: usize) -> ContextProjectionWork {
    let fields = (0..width)
        .map(|index| (format!("field_{index}"), Type::Unknown))
        .collect::<Vec<_>>();
    let projected = (0..width)
        .rev()
        .map(|index| (format!("field_{index}"), Type::named("Int", Vec::new())))
        .collect::<Vec<_>>();
    let mut current = Rc::new(Type::Record(fields));
    let projected = Rc::new(Type::Record(projected));
    reset_context_classification_work();
    merge_projected_type_holes(&mut current, &projected);
    take_context_classification_work()
}

fn measured_function_merge(width: usize) -> ContextProjectionWork {
    let mut current = Rc::new(Type::function(
        vec![Type::Unknown; width],
        Type::Unknown,
        Vec::new(),
    ));
    let projected = Rc::new(Type::function(
        vec![Type::named("Int", Vec::new()); width],
        Type::named("Int", Vec::new()),
        Vec::new(),
    ));
    reset_context_classification_work();
    merge_projected_type_holes(&mut current, &projected);
    take_context_classification_work()
}

#[test]
fn projection_structural_merge_work_grows_linearly() {
    for measure in [
        measured_record_merge as fn(usize) -> ContextProjectionWork,
        measured_function_merge,
    ] {
        let measurements = [16, 32, 64].map(measure);
        assert!(measurements[0].structural_merge_probes >= 16);
        for adjacent in measurements.windows(2) {
            assert!(
                adjacent[1].structural_merge_probes <= adjacent[0].structural_merge_probes * 2 + 2,
                "structural projection merging must be linear: {measurements:?}",
            );
        }
    }
}

#[test]
fn projection_record_merge_preserves_first_matching_field_semantics() {
    let mut current = Rc::new(Type::Record(vec![
        ("field".to_string(), Type::Unknown),
        ("field".to_string(), Type::Unknown),
    ]));
    let projected = Rc::new(Type::Record(vec![
        ("field".to_string(), Type::named("Int", Vec::new())),
        ("field".to_string(), Type::named("String", Vec::new())),
    ]));

    merge_projected_type_holes(&mut current, &projected);

    let Type::Record(fields) = current.as_ref() else {
        panic!("record projection result");
    };
    assert!(fields.iter().all(|(_, ty)| ty.render() == "Int"));
}
