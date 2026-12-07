use super::*;

struct Variances;

impl ParameterVarianceLookup for Variances {
    fn parameter_variances_for_identity(
        &self,
        identity: &str,
        arity: usize,
    ) -> Option<&[Variance]> {
        if arity != 1 {
            return None;
        }
        match identity {
            "pkg::Producer" => Some(&[Variance::Covariant]),
            "pkg::Consumer" => Some(&[Variance::Contravariant]),
            "pkg::Phantom" => Some(&[Variance::Irrelevant]),
            _ => None,
        }
    }
}

fn refinement(variants: &[&str]) -> Type {
    Type::VariantRefinement {
        name: "State".into(),
        identity: "pkg::State".into(),
        args: Vec::new().into(),
        variants: variants.iter().map(|name| name.to_string()).collect(),
        unresolved_alternatives: Vec::new(),
    }
}

fn record(fields: &[(&str, Type)]) -> Type {
    Type::Record(
        fields
            .iter()
            .map(|(name, ty)| (name.to_string(), ty.clone()))
            .collect(),
    )
}

fn assert_assignments(cases: impl IntoIterator<Item = (Type, Type, bool)>) {
    for (expected, actual, accepted) in cases {
        assert_eq!(
            is_assignable_with_registry(&expected, &actual, &Variances),
            accepted,
            "{expected:?} <- {actual:?}"
        );
    }
}

#[test]
fn ordinary_assignment_preserves_unknown_and_record_width() {
    let broad = refinement(&["Ready", "Closed"]);
    let narrow = refinement(&["Ready"]);
    assert_assignments([
        (Type::Unknown, Type::int(), true),
        (Type::int(), Type::Unknown, true),
        (
            record(&[("item", broad.clone())]),
            record(&[("extra", Type::string()), ("item", narrow.clone())]),
            true,
        ),
        (
            record(&[("item", broad)]),
            record(&[("other", narrow)]),
            false,
        ),
    ]);
}

#[test]
fn ordinary_assignment_preserves_function_polarity_and_effect_subset() {
    let broad = refinement(&["Ready", "Closed"]);
    let narrow = refinement(&["Ready"]);
    let function =
        |input: &Type, output: &Type, variadic: Option<&Type>, effects: &[&str]| Type::Function {
            params: vec![input.clone()].into(),
            variadic: variadic.cloned().map(Box::new),
            return_type: Box::new(output.clone()),
            effects: effects.iter().map(|effect| effect.to_string()).collect(),
        };
    let expected = function(&narrow, &broad, Some(&narrow), &["fs"]);
    let actual = function(&broad, &narrow, Some(&broad), &[]);
    assert_assignments([
        (expected.clone(), actual.clone(), true),
        (actual, expected.clone(), false),
        (
            expected.clone(),
            function(&broad, &narrow, None, &[]),
            false,
        ),
        (
            expected,
            function(&broad, &narrow, Some(&broad), &["net"]),
            false,
        ),
    ]);
}

#[test]
fn ordinary_assignment_preserves_nominal_refinement_directions() {
    let broad = refinement(&["Ready", "Closed"]);
    let narrow = refinement(&["Ready"]);
    assert_assignments([
        (broad.clone(), narrow.clone(), true),
        (narrow.clone(), broad.clone(), false),
        (
            Type::resolved_named("State", "pkg::State", vec![]),
            narrow.clone(),
            true,
        ),
        (
            narrow.clone(),
            Type::resolved_named("State", "pkg::State", vec![]),
            false,
        ),
        (
            Type::option(broad.clone()),
            Type::option(narrow.clone()),
            true,
        ),
        (
            Type::resolved_named("Box", "pkg::Box", vec![broad]),
            Type::resolved_named("Box", "pkg::Box", vec![narrow.clone()]),
            false,
        ),
        (
            Type::resolved_named("Alias", "pkg::State", vec![]),
            Type::resolved_named("State", "pkg::State", vec![]),
            true,
        ),
        (
            Type::resolved_named("State", "other::State", vec![]),
            narrow,
            false,
        ),
    ]);
}

#[test]
fn named_argument_entry_preserves_variance_and_identity_fallbacks() {
    let broad: TypeArgs = vec![refinement(&["Ready", "Closed"])].into();
    let narrow: TypeArgs = vec![refinement(&["Ready"])].into();
    for (identity, forward, reverse) in [
        ("pkg::Producer", true, false),
        ("pkg::Consumer", false, true),
        ("pkg::Phantom", true, true),
        ("pkg::UnknownVariance", false, false),
    ] {
        assert_eq!(
            named_args_are_assignable_with_registry(
                identity, &broad, identity, &narrow, &Variances
            ),
            forward,
            "{identity}"
        );
        assert_eq!(
            named_args_are_assignable_with_registry(
                identity, &narrow, identity, &broad, &Variances
            ),
            reverse,
            "{identity}"
        );
    }
    assert!(!named_args_are_assignable_with_registry(
        "pkg::Producer",
        &broad,
        "Producer",
        &narrow,
        &Variances
    ));
    assert!(!named_args_are_assignable_with_registry(
        "pkg::Producer",
        &broad,
        "pkg::Producer",
        &Vec::new().into(),
        &Variances
    ));
    assert!(is_assignable(
        &Type::option(broad[0].clone()),
        &Type::option(narrow[0].clone())
    ));
    assert!(!is_assignable(
        &Type::resolved_named("Producer", "pkg::Producer", broad.into_vec()),
        &Type::resolved_named("Producer", "pkg::Producer", narrow.into_vec())
    ));
}

#[test]
fn ordinary_assignability_indexes_reordered_record_fields_once() {
    let measurements = [128, 256, 512].map(|width| {
        let expected = Type::Record(
            (0..width)
                .map(|index| (format!("field{index}"), Type::int()))
                .collect(),
        );
        let Type::Record(fields) = &expected else {
            unreachable!()
        };
        let actual = Type::Record(fields.iter().rev().cloned().collect());
        reset_record_field_match_work();
        let started = std::time::Instant::now();
        assert!(is_assignable_with_registry(&expected, &actual, &Variances));
        let elapsed = started.elapsed();
        let work = take_record_field_match_work();
        eprintln!(
            "ordinary record assignability: width={width} elapsed={elapsed:?} indexed_work={work}"
        );
        (width, work)
    });
    for (width, work) in measurements {
        assert_eq!(
            work,
            width * 2,
            "index actual fields once and look up each expected field once"
        );
    }
}

#[test]
fn identical_recovery_records_keep_the_entrypoint_equality_policy() {
    let malformed = || record(&[("x", Type::int()), ("x", Type::string())]);
    let expected = record(&[("value", malformed())]);
    let actual = record(&[("value", malformed()), ("extra", Type::bool())]);
    assert!(is_assignable_with_registry(&expected, &actual, &Variances));
    assert!(!is_assignable_nested_with_registry(
        &expected, &actual, &Variances
    ));
    let expected = Type::vec(malformed());
    let actual = Type::vec(malformed());
    assert!(is_assignable_with_registry(&expected, &actual, &Variances));
    assert!(!is_assignable_nested_with_registry(
        &expected, &actual, &Variances
    ));
    let Type::Named { identity, args, .. } = &expected else {
        unreachable!()
    };
    let Type::Named {
        args: actual_args, ..
    } = &actual
    else {
        unreachable!()
    };
    assert!(named_args_are_assignable_with_registry(
        identity,
        args,
        identity,
        actual_args,
        &Variances
    ));
}
