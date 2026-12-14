use super::*;

pub(crate) fn same_type_identity(
    expected_name: &str,
    expected_identity: &str,
    actual_name: &str,
    actual_identity: &str,
) -> bool {
    if Type::is_compiler_covariant_identity(expected_identity)
        != Type::is_compiler_covariant_identity(actual_identity)
    {
        return false;
    }

    expected_identity == actual_identity
        || (expected_name == actual_name
            && (expected_identity == expected_name || actual_identity == actual_name))
}

pub(crate) fn invariant_args_match(expected: &[Type], actual: &[Type]) -> bool {
    invariant_args_match_with_registry(expected, actual, None)
}

pub(super) fn same_type_identity_with_registry(
    expected_name: &str,
    expected_identity: &str,
    actual_name: &str,
    actual_identity: &str,
    adts: Option<&dyn ParameterVarianceLookup>,
) -> bool {
    same_type_identity(
        expected_name,
        expected_identity,
        actual_name,
        actual_identity,
    ) && (expected_identity == actual_identity
            // A bare spelling may be a recovery type, but can also identify
            // a real declaration. Never use recovery to equate two declarations.
            || !adts.is_some_and(|adts| {
                adts.known_distinct_type_identities(expected_identity, actual_identity)
            }))
}

pub(super) fn invariant_args_match_with_registry(
    expected: &[Type],
    actual: &[Type],
    adts: Option<&dyn ParameterVarianceLookup>,
) -> bool {
    if expected.len() != actual.len() {
        return false;
    }
    let mut pending = expected.iter().zip(actual).collect::<Vec<_>>();
    while let Some((expected, actual)) = pending.pop() {
        if !invariant_pair_matches(expected, actual, adts, &mut pending) {
            return false;
        }
    }
    true
}

fn invariant_pair_matches<'a>(
    expected: &'a Type,
    actual: &'a Type,
    adts: Option<&dyn ParameterVarianceLookup>,
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    match (expected, actual) {
        (Type::Unknown, _) | (_, Type::Unknown) => true,
        (
            Type::Named {
                name: expected_name,
                identity: expected_identity,
                args: expected_args,
            },
            Type::Named {
                name: actual_name,
                identity: actual_identity,
                args: actual_args,
            },
        ) => invariant_named_args_match(
            NamedInvariantParts {
                name: expected_name,
                identity: expected_identity,
                args: expected_args,
            },
            NamedInvariantParts {
                name: actual_name,
                identity: actual_identity,
                args: actual_args,
            },
            adts,
            pending,
        ),
        (
            Type::VariantRefinement {
                name: expected_name,
                identity: expected_identity,
                args: expected_args,
                variants: expected_variants,
                ..
            },
            Type::VariantRefinement {
                name: actual_name,
                identity: actual_identity,
                args: actual_args,
                variants: actual_variants,
                ..
            },
        ) => invariant_variant_args_match(
            VariantInvariantParts {
                named: NamedInvariantParts {
                    name: expected_name,
                    identity: expected_identity,
                    args: expected_args,
                },
                variants: expected_variants,
            },
            VariantInvariantParts {
                named: NamedInvariantParts {
                    name: actual_name,
                    identity: actual_identity,
                    args: actual_args,
                },
                variants: actual_variants,
            },
            adts,
            pending,
        ),
        (Type::Record(expected_fields), Type::Record(actual_fields)) => {
            invariant_record_fields_match(expected_fields, actual_fields, pending)
        }
        (
            Type::Function {
                params: expected_params,
                variadic: expected_variadic,
                return_type: expected_return,
                effects: expected_effects,
            },
            Type::Function {
                params: actual_params,
                variadic: actual_variadic,
                return_type: actual_return,
                effects: actual_effects,
            },
        ) => invariant_function_parts_match(
            FunctionInvariantParts {
                params: expected_params,
                variadic: expected_variadic,
                return_type: expected_return,
                effects: expected_effects,
            },
            FunctionInvariantParts {
                params: actual_params,
                variadic: actual_variadic,
                return_type: actual_return,
                effects: actual_effects,
            },
            pending,
        ),
        _ => false,
    }
}

#[derive(Clone, Copy)]
struct NamedInvariantParts<'a> {
    name: &'a str,
    identity: &'a str,
    args: &'a [Type],
}

#[derive(Clone, Copy)]
struct VariantInvariantParts<'a> {
    named: NamedInvariantParts<'a>,
    variants: &'a [String],
}

#[derive(Clone, Copy)]
struct FunctionInvariantParts<'a> {
    params: &'a [Type],
    variadic: &'a Option<Box<Type>>,
    return_type: &'a Type,
    effects: &'a [String],
}

fn invariant_named_args_match<'a>(
    expected: NamedInvariantParts<'a>,
    actual: NamedInvariantParts<'a>,
    adts: Option<&dyn ParameterVarianceLookup>,
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    if !invariant_named_identity_and_arity_match(expected, actual, adts) {
        return false;
    }
    pending.extend(expected.args.iter().zip(actual.args));
    true
}

fn invariant_variant_args_match<'a>(
    expected: VariantInvariantParts<'a>,
    actual: VariantInvariantParts<'a>,
    adts: Option<&dyn ParameterVarianceLookup>,
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    if !invariant_named_identity_and_arity_match(expected.named, actual.named, adts)
        || expected.variants != actual.variants
    {
        return false;
    }
    pending.extend(expected.named.args.iter().zip(actual.named.args));
    true
}

fn invariant_named_identity_and_arity_match(
    expected: NamedInvariantParts<'_>,
    actual: NamedInvariantParts<'_>,
    adts: Option<&dyn ParameterVarianceLookup>,
) -> bool {
    same_type_identity_with_registry(
        expected.name,
        expected.identity,
        actual.name,
        actual.identity,
        adts,
    ) && expected.args.len() == actual.args.len()
}

fn invariant_record_fields_match<'a>(
    expected_fields: &'a [(String, Type)],
    actual_fields: &'a [(String, Type)],
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    if expected_fields.len() != actual_fields.len() {
        return false;
    }
    let actual_by_name = index_record_fields(actual_fields);
    for (name, expected_ty) in expected_fields {
        let Some(actual_ty) = indexed_record_field(&actual_by_name, name) else {
            return false;
        };
        pending.push((expected_ty, actual_ty));
    }
    true
}

fn invariant_function_parts_match<'a>(
    expected: FunctionInvariantParts<'a>,
    actual: FunctionInvariantParts<'a>,
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    if expected.params.len() != actual.params.len()
        || expected.variadic.is_some() != actual.variadic.is_some()
        || expected.effects.len() != actual.effects.len()
        || !expected
            .effects
            .iter()
            .all(|expected| actual.effects.contains(expected))
    {
        return false;
    }
    pending.extend(expected.params.iter().zip(actual.params));
    if let (Some(expected), Some(actual)) =
        (expected.variadic.as_deref(), actual.variadic.as_deref())
    {
        pending.push((expected, actual));
    }
    pending.push((expected.return_type, actual.return_type));
    true
}

pub(super) fn invariant_types_match(
    expected: &Type,
    actual: &Type,
    adts: Option<&dyn ParameterVarianceLookup>,
) -> bool {
    invariant_args_match_with_registry(
        std::slice::from_ref(expected),
        std::slice::from_ref(actual),
        adts,
    )
}
