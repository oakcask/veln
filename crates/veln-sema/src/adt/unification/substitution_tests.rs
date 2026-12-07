use super::*;

fn function_with_refinement(first: Type, second: Type) -> Type {
    let unresolved = vec![(
        "Other".to_string(),
        vec![Type::named("$param0", Vec::new())],
        "unresolved_variant".to_string(),
    )];
    Type::Function {
        params: vec![Type::Record(vec![
            (
                "first".to_string(),
                Type::resolved_named("Box", "pkg::Box", vec![first.clone()]),
            ),
            ("second".to_string(), second.clone()),
        ])]
        .into(),
        variadic: Some(Box::new(first.clone())),
        return_type: Box::new(Type::VariantRefinement {
            name: "State".into(),
            identity: "pkg::State".into(),
            args: vec![second, first].into(),
            variants: vec!["Ready".to_string(), "Done".to_string()].into(),
            unresolved_alternatives: unresolved.clone(),
        }),
        effects: vec!["fs".to_string(), "...E".to_string()],
    }
}

#[test]
fn substitution_preserves_structure_and_opaque_refinement_alternatives() {
    let original = function_with_refinement(
        Type::named("$param0", Vec::new()),
        Type::named("$param1", Vec::new()),
    );
    let mut indices = Vec::new();
    let result = substitute_type_parameters_with(&original, &mut |index| {
        indices.push(index);
        [Type::int(), Type::string()].get(index).cloned()
    });

    assert_eq!(
        result,
        function_with_refinement(Type::int(), Type::string())
    );
    assert_eq!(indices, [0, 1, 0, 1, 0]);
    assert_eq!(
        original,
        function_with_refinement(
            Type::named("$param0", Vec::new()),
            Type::named("$param1", Vec::new())
        )
    );
}

#[test]
fn substitution_keeps_placeholder_recognition_and_single_pass_replacements() {
    let replacement = Type::option(Type::named("$param1", Vec::new()));
    let arguments = [replacement.clone(), Type::int()];
    for (template, expected) in [
        (Type::named("$param0", Vec::new()), replacement),
        (Type::named("$param2", Vec::new()), Type::Unknown),
        (Type::named("$parambad", Vec::new()), Type::Unknown),
        (Type::named("$param", Vec::new()), Type::Unknown),
        (Type::Unknown, Type::Unknown),
        (
            Type::resolved_named("T", "$param0", Vec::new()),
            Type::resolved_named("T", "$param0", Vec::new()),
        ),
        (
            Type::named("$param0", vec![Type::named("$param1", Vec::new())]),
            Type::named("$param0", vec![Type::int()]),
        ),
    ] {
        assert_eq!(
            substitute_type_parameters(&template, &arguments),
            expected,
            "{template:?}"
        );
    }
}
