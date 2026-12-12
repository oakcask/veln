use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_refinement_argument_types(
    arguments: &[veln_ast::VariantRefinementTypeArgument],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    errors: &mut Vec<(String, String, SourceSpan)>,
    visited_paths: &mut HashMap<PathOccurrence, bool>,
    union_base_failures: &mut Vec<VariantUnionBaseFailure>,
    unknown_variant_occurrences: &mut HashSet<PathOccurrence>,
    unavailable_variant_occurrences: &mut HashSet<PathOccurrence>,
    unresolved_base_occurrences: &mut HashSet<PathOccurrence>,
    declaration_type_parameters: &TypeParameterIdentityContext<'_>,
    materialized_refinements: &mut HashMap<PathOccurrence, Option<RecoveredType>>,
) -> Option<Vec<RecoveredType>> {
    let mut recovered = Vec::with_capacity(arguments.len());
    let mut all_arguments_recovered = true;
    for argument in arguments {
        let argument = collect_refinement_argument_type(
            argument,
            current_module,
            environment,
            errors,
            visited_paths,
            union_base_failures,
            unknown_variant_occurrences,
            unavailable_variant_occurrences,
            unresolved_base_occurrences,
            declaration_type_parameters,
            materialized_refinements,
        );
        match argument {
            Some(argument) => recovered.push(argument),
            None => all_arguments_recovered = false,
        }
    }
    all_arguments_recovered.then_some(recovered)
}

#[allow(clippy::too_many_arguments)]
fn collect_refinement_argument_type(
    argument: &veln_ast::VariantRefinementTypeArgument,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    errors: &mut Vec<(String, String, SourceSpan)>,
    visited_paths: &mut HashMap<PathOccurrence, bool>,
    union_base_failures: &mut Vec<VariantUnionBaseFailure>,
    unknown_variant_occurrences: &mut HashSet<PathOccurrence>,
    unavailable_variant_occurrences: &mut HashSet<PathOccurrence>,
    unresolved_base_occurrences: &mut HashSet<PathOccurrence>,
    declaration_type_parameters: &TypeParameterIdentityContext<'_>,
    materialized_refinements: &mut HashMap<PathOccurrence, Option<RecoveredType>>,
) -> Option<RecoveredType> {
    let argument_errors_start = errors.len();
    collect_independent_refinement_errors(
        &argument.ty_refinements,
        &argument.ty_paths,
        current_module,
        environment,
        errors,
        visited_paths,
        union_base_failures,
        unknown_variant_occurrences,
        unavailable_variant_occurrences,
        unresolved_base_occurrences,
        declaration_type_parameters,
        materialized_refinements,
    );
    if errors.len() != argument_errors_start {
        return None;
    }
    let (skeleton, recovery_slots) = type_argument_skeleton(argument);
    crate::pipeline::record_variant_refinement_recovery_materialization(skeleton.len());
    let ty = match parse_type_annotation_with_recovery_slots(&skeleton, &recovery_slots) {
        Ok(ty) => ty,
        Err(error) => {
            let written = render_type_argument(argument);
            errors.push((written, error, argument.span.clone()));
            return None;
        }
    };
    if let Some(error) = environment.variant_refinement_arity_error(&ty, current_module) {
        let written = render_type_argument(argument);
        errors.push((written, error, argument.span.clone()));
        return None;
    }
    if !environment.type_annotation_is_fully_resolved_with_context(
        &ty,
        current_module,
        declaration_type_parameters,
    ) {
        return None;
    }
    materialize_refinement_argument(
        argument,
        ty,
        current_module,
        environment,
        declaration_type_parameters,
        materialized_refinements,
    )
}

fn materialize_refinement_argument(
    argument: &veln_ast::VariantRefinementTypeArgument,
    ty: Type,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    declaration_type_parameters: &TypeParameterIdentityContext<'_>,
    materialized_refinements: &mut HashMap<PathOccurrence, Option<RecoveredType>>,
) -> Option<RecoveredType> {
    let mut child_refinements = argument.ty_refinements.iter().map(|refinement| {
        materialized_refinements
            .remove(&span_occurrence(&refinement.span))
            .flatten()
    });
    let mut replacements = Vec::new();
    if !collect_recovery_replacements(&ty, &mut child_refinements, &mut replacements)
        || child_refinements.next().is_some()
    {
        return None;
    }
    let replacement_nodes = replacements
        .iter()
        .map(|replacement| replacement.nodes)
        .sum::<usize>();
    let replacement_count = replacements.len();
    let mut replacement_types = replacements.into_iter().map(|replacement| replacement.ty);
    let canonical = environment.canonicalize_type_annotation_with_context(
        ty,
        current_module,
        declaration_type_parameters,
    );
    let canonical_nodes = type_node_count(&canonical);
    crate::pipeline::record_variant_refinement_recovery_materialization(canonical_nodes);
    let local_nodes = canonical_nodes - replacement_count;
    crate::pipeline::record_variant_refinement_recovery_type_materialization(local_nodes);
    let recovered_argument = replace_recovery_slots(canonical, &mut replacement_types);
    if replacement_types.next().is_some() {
        return None;
    }
    Some(RecoveredType {
        ty: recovered_argument,
        nodes: local_nodes + replacement_nodes,
    })
}

fn type_argument_skeleton(
    argument: &veln_ast::VariantRefinementTypeArgument,
) -> (String, Vec<std::ops::Range<usize>>) {
    let mut text = String::new();
    let mut slots = Vec::with_capacity(argument.ty_refinements.len());
    for (index, fragment) in argument.ty_fragments.iter().enumerate() {
        text.push_str(fragment);
        if index < argument.ty_refinements.len() {
            let start = text.len();
            text.push_str("unknown");
            slots.push(start..text.len());
        }
    }
    (text, slots)
}

fn collect_recovery_replacements(
    ty: &Type,
    child_refinements: &mut impl Iterator<Item = Option<RecoveredType>>,
    replacements: &mut Vec<RecoveredType>,
) -> bool {
    match ty {
        Type::InferenceSlot(_) => true,
        Type::RecoverySlot(_) => {
            let Some(Some(child)) = child_refinements.next() else {
                return false;
            };
            replacements.push(child);
            true
        }
        Type::Named { args, .. } => args
            .iter()
            .all(|arg| collect_recovery_replacements(arg, child_refinements, replacements)),
        Type::VariantRefinement { args, .. } => args
            .iter()
            .all(|arg| collect_recovery_replacements(arg, child_refinements, replacements)),
        Type::Record(fields) => fields
            .iter()
            .all(|(_, ty)| collect_recovery_replacements(ty, child_refinements, replacements)),
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } => {
            params
                .iter()
                .all(|ty| collect_recovery_replacements(ty, child_refinements, replacements))
                && variadic.as_deref().is_none_or(|ty| {
                    collect_recovery_replacements(ty, child_refinements, replacements)
                })
                && collect_recovery_replacements(return_type, child_refinements, replacements)
        }
        Type::Unknown => true,
    }
}

fn replace_recovery_slots(ty: Type, replacements: &mut impl Iterator<Item = Type>) -> Type {
    match ty {
        Type::InferenceSlot(index) => Type::InferenceSlot(index),
        Type::RecoverySlot(_) => replacements.next().unwrap_or(Type::Unknown),
        Type::Unknown => Type::Unknown,
        Type::Named {
            name,
            identity,
            args,
        } => Type::Named {
            name,
            identity,
            args: args
                .into_iter()
                .map(|arg| replace_recovery_slots(arg, replacements))
                .collect(),
        },
        Type::VariantRefinement {
            name,
            identity,
            args,
            variants,
            unresolved_alternatives,
        } => Type::VariantRefinement {
            name,
            identity,
            args: args
                .into_iter()
                .map(|arg| replace_recovery_slots(arg, replacements))
                .collect(),
            variants,
            unresolved_alternatives,
        },
        Type::Record(fields) => Type::Record(
            fields
                .into_iter()
                .map(|(name, ty)| (name, replace_recovery_slots(ty, replacements)))
                .collect(),
        ),
        Type::Function {
            params,
            variadic,
            return_type,
            effects,
        } => Type::Function {
            params: params
                .into_iter()
                .map(|ty| replace_recovery_slots(ty, replacements))
                .collect(),
            variadic: variadic.map(|ty| Box::new(replace_recovery_slots(*ty, replacements))),
            return_type: Box::new(replace_recovery_slots(*return_type, replacements)),
            effects,
        },
    }
}
