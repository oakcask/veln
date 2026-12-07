use super::*;

fn callback(effects: &[&str]) -> Type {
    Type::function(
        vec![Type::int()],
        Type::string(),
        effects.iter().map(|effect| (*effect).to_string()).collect(),
    )
}

fn nested_signature(leaf: Type) -> Type {
    Type::Function {
        params: vec![Type::Record(vec![
            (
                "named".to_string(),
                Type::resolved_named("Box", "pkg::Box", vec![leaf.clone()]),
            ),
            ("unknown".to_string(), Type::Unknown),
            ("other_row".to_string(), callback(&["...Other"])),
        ])]
        .into(),
        variadic: Some(Box::new(leaf.clone())),
        return_type: Box::new(Type::VariantRefinement {
            name: "State".into(),
            identity: "pkg::State".into(),
            args: vec![leaf].into(),
            variants: vec!["Ready".to_string(), "Done".to_string()].into(),
            unresolved_alternatives: vec![(
                "Missing".to_string(),
                vec![callback(&["...E"])],
                "unresolved_variant".to_string(),
            )],
        }),
        effects: vec!["...Outer".to_string(), "fs".to_string()],
    }
}

#[test]
fn instantiation_reaches_nested_signatures_but_keeps_unresolved_alternatives_opaque() {
    let original = nested_signature(callback(&["fs", "...E", "stdio", "...Other", "...E"]));
    let substitutions = vec![(
        "E".to_string(),
        vec![
            "db".to_string(),
            "stdio".to_string(),
            "...Caller".to_string(),
        ],
    )];

    assert_eq!(
        instantiate_effect_rows_in_type(&original, &substitutions),
        nested_signature(callback(&["fs", "db", "stdio", "...Caller", "...Other"]))
    );
    assert_eq!(
        original,
        nested_signature(callback(&["fs", "...E", "stdio", "...Other", "...E"]))
    );
    assert_eq!(
        instantiate_effect_rows_in_type(&Type::Unknown, &substitutions),
        Type::Unknown
    );
}

#[test]
fn empty_and_missing_row_substitutions_keep_distinct_nested_results() {
    let original = nested_signature(callback(&["fs", "...E"]));

    assert_eq!(
        instantiate_effect_rows_in_type(&original, &vec![("E".to_string(), Vec::new())]),
        nested_signature(callback(&["fs"]))
    );
    assert_eq!(
        instantiate_effect_rows_in_type(&original, &Vec::new()),
        original
    );
}

#[test]
fn masking_replaces_only_matching_function_nodes_and_keeps_opaque_alternatives() {
    let original = nested_signature(callback(&["fs", "...E"]));

    assert_eq!(
        mask_call_bound_effect_row(&original, "E"),
        nested_signature(Type::Unknown)
    );
    assert_eq!(
        mask_call_bound_effect_row(&original, "Outer"),
        Type::Unknown
    );
    assert_eq!(mask_call_bound_effect_row(&original, "Missing"), original);
    assert_eq!(
        mask_call_bound_effect_row(&Type::Unknown, "E"),
        Type::Unknown
    );
    assert_eq!(original, nested_signature(callback(&["fs", "...E"])));
}
