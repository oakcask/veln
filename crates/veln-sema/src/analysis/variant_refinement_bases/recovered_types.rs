use super::*;

pub(super) fn span_occurrence(span: &SourceSpan) -> PathOccurrence {
    (span.file.clone(), span.start.offset, span.end.offset)
}

pub(super) fn type_node_count(ty: &Type) -> usize {
    match ty {
        Type::InferenceSlot(_) => 0,
        Type::RecoverySlot(_) => 1,
        Type::Unknown => 1,
        Type::Named { args, .. } | Type::VariantRefinement { args, .. } => {
            1 + args.iter().map(type_node_count).sum::<usize>()
        }
        Type::Record(fields) => {
            1 + fields
                .iter()
                .map(|(_, field)| type_node_count(field))
                .sum::<usize>()
        }
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } => {
            1 + params.iter().map(type_node_count).sum::<usize>()
                + variadic.as_deref().map(type_node_count).unwrap_or_default()
                + type_node_count(return_type)
        }
    }
}

pub(super) fn refinement_with_arguments(ty: Type, arguments: Vec<Type>) -> Option<Type> {
    match ty {
        Type::Named { name, identity, .. } => Some(Type::Named {
            name,
            identity,
            args: arguments.into(),
        }),
        Type::VariantRefinement {
            name,
            identity,
            variants,
            unresolved_alternatives,
            ..
        } => Some(Type::VariantRefinement {
            name,
            identity,
            args: arguments.into(),
            variants,
            unresolved_alternatives,
        }),
        _ => None,
    }
}

pub(super) fn merge_refinement_alternative(
    expected: Type,
    actual: Type,
    seen_variants: &mut HashSet<String>,
) -> Type {
    if matches!(expected, Type::Named { .. }) {
        return expected;
    }
    let Type::VariantRefinement {
        name,
        identity,
        args,
        variants,
        unresolved_alternatives,
    } = expected
    else {
        unreachable!("union alternatives have a recovered variant-refinement base");
    };
    let Type::VariantRefinement {
        variants: actual_variants,
        ..
    } = actual
    else {
        return Type::VariantRefinement {
            name,
            identity,
            args,
            variants,
            unresolved_alternatives,
        };
    };
    let mut variants = variants.to_vec();
    for variant in actual_variants.iter() {
        if seen_variants.insert(variant.clone()) {
            variants.push(variant.clone());
        }
    }
    Type::VariantRefinement {
        name,
        identity,
        args,
        variants: variants.into(),
        unresolved_alternatives,
    }
}

pub(super) fn canonicalize_recovered_refinement(ty: Type, environment: &TypeEnvironment) -> Type {
    let Some(declaration_order) = environment.adts.variant_declaration_order_for_type(&ty) else {
        return ty;
    };
    let Type::VariantRefinement {
        name,
        identity,
        args,
        variants,
        unresolved_alternatives,
    } = ty
    else {
        return ty;
    };
    let requested = variants.iter().map(String::as_str).collect::<HashSet<_>>();
    let canonical_variants = (0..declaration_order.len())
        .filter_map(|rank| declaration_order.name(rank))
        .filter(|variant| requested.contains(variant))
        .map(str::to_string)
        .collect::<Vec<_>>();
    if canonical_variants.len() == declaration_order.len() {
        Type::Named {
            name,
            identity,
            args,
        }
    } else {
        Type::VariantRefinement {
            name,
            identity,
            args,
            variants: canonical_variants.into(),
            unresolved_alternatives,
        }
    }
}

pub(super) fn variant_refinement_base_identity_and_arguments(ty: &Type) -> Option<(&str, &[Type])> {
    match ty {
        Type::Named { identity, args, .. } | Type::VariantRefinement { identity, args, .. } => {
            Some((identity, args))
        }
        _ => None,
    }
}

pub(super) fn same_variant_refinement_base(expected: &Type, actual: &Type) -> bool {
    match (
        variant_refinement_base_identity_and_arguments(expected),
        variant_refinement_base_identity_and_arguments(actual),
    ) {
        (Some((expected_identity, expected_args)), Some((actual_identity, actual_args))) => {
            expected_identity == actual_identity
                && crate::type_relations::invariant_args_match(expected_args, actual_args)
                && expected_args
                    .iter()
                    .zip(actual_args)
                    .all(|(expected, actual)| resolved_type_identities_match(expected, actual))
        }
        _ => false,
    }
}

fn resolved_type_identities_match(expected: &Type, actual: &Type) -> bool {
    match (expected, actual) {
        (
            Type::Named {
                identity: expected_identity,
                args: expected_args,
                ..
            }
            | Type::VariantRefinement {
                identity: expected_identity,
                args: expected_args,
                ..
            },
            Type::Named {
                identity: actual_identity,
                args: actual_args,
                ..
            }
            | Type::VariantRefinement {
                identity: actual_identity,
                args: actual_args,
                ..
            },
        ) => {
            expected_identity == actual_identity
                && expected_args.len() == actual_args.len()
                && expected_args
                    .iter()
                    .zip(actual_args)
                    .all(|(expected, actual)| resolved_type_identities_match(expected, actual))
        }
        (Type::Record(expected), Type::Record(actual)) => {
            crate::type_relations::record_fields_match_by_name(
                expected,
                actual,
                resolved_type_identities_match,
            )
        }
        (
            Type::Function {
                params: expected_params,
                variadic: expected_variadic,
                return_type: expected_return,
                ..
            },
            Type::Function {
                params: actual_params,
                variadic: actual_variadic,
                return_type: actual_return,
                ..
            },
        ) => {
            expected_params.len() == actual_params.len()
                && expected_params
                    .iter()
                    .zip(actual_params)
                    .all(|(expected, actual)| resolved_type_identities_match(expected, actual))
                && match (expected_variadic, actual_variadic) {
                    (Some(expected), Some(actual)) => {
                        resolved_type_identities_match(expected, actual)
                    }
                    (None, None) => true,
                    _ => false,
                }
                && resolved_type_identities_match(expected_return, actual_return)
        }
        (Type::Unknown, Type::Unknown) => true,
        _ => true,
    }
}

pub(super) fn alternative_span(alternative: &veln_ast::VariantRefinementAlternative) -> SourceSpan {
    let mut span = joined_span(&alternative.base.segment_spans);
    span.end = alternative.variant_span.end;
    span
}
