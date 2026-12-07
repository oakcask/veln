use super::*;

fn parameter(identity: &str) -> Type {
    Type::resolved_named("T", identity, Vec::new())
}

#[test]
fn substitution_preserves_structure_and_nominal_metadata() {
    let structure = |first: Type, second: Type| Type::Function {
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
            unresolved_alternatives: Vec::new(),
        }),
        effects: vec!["fs".to_string(), "...E".to_string()],
    };
    let original = structure(parameter("first"), parameter("second"));
    let first = Type::int();
    let second = Type::string();
    let substitutions = HashMap::from([("first", &first), ("second", &second)]);

    assert_eq!(
        substitute(&original, &substitutions),
        structure(Type::int(), Type::string())
    );
    assert_eq!(original, structure(parameter("first"), parameter("second")));
    assert_eq!(substitute(&Type::Unknown, &substitutions), Type::Unknown);
}

#[test]
fn substitution_uses_identity_and_does_not_rewrite_replacements() {
    let first = parameter("first");
    let second = parameter("second");
    let replacement = Type::option(second.clone());
    let concrete = Type::int();
    let substitutions = HashMap::from([("first", &replacement), ("second", &concrete)]);
    let original = Type::Record(vec![
        ("selected".to_string(), first),
        ("same_spelling".to_string(), parameter("unrelated")),
        (
            "not_a_binder".to_string(),
            Type::resolved_named("T", "first", vec![second]),
        ),
    ]);

    assert_eq!(
        substitute(&original, &substitutions),
        Type::Record(vec![
            ("selected".to_string(), replacement.clone()),
            ("same_spelling".to_string(), parameter("unrelated")),
            (
                "not_a_binder".to_string(),
                Type::resolved_named("T", "first", vec![Type::int()])
            ),
        ])
    );
}

#[test]
fn substitution_reaches_unresolved_refinement_arguments() {
    let original = Type::VariantRefinement {
        name: "State".into(),
        identity: "pkg::State".into(),
        args: vec![parameter("first")].into(),
        variants: vec!["Ready".to_string()].into(),
        unresolved_alternatives: vec![(
            "Other".to_string(),
            vec![Type::option(parameter("first")), Type::Unknown],
            "unresolved_variant".to_string(),
        )],
    };
    let concrete = Type::string();
    let substitutions = HashMap::from([("first", &concrete)]);
    let expected = Type::VariantRefinement {
        name: "State".into(),
        identity: "pkg::State".into(),
        args: vec![Type::string()].into(),
        variants: vec!["Ready".to_string()].into(),
        unresolved_alternatives: vec![(
            "Other".to_string(),
            vec![Type::option(Type::string()), Type::Unknown],
            "unresolved_variant".to_string(),
        )],
    };

    assert_eq!(substitute(&original, &substitutions), expected);
}
