use super::unification::{
    core_payload_type_from_args, fill_core_type_parameters, fill_type_parameters, named_part,
    named_parts2, payload_type_from_args,
};
use veln_core::CoreType;

use crate::semantic_model::Type;

use super::descriptors::{AdtConstructor, AdtDescriptor};
#[cfg(test)]
use crate::source_less_names::InvalidStandardSymbolCase;

#[cfg(test)]
use super::builtin_descriptors::build_builtin_descriptors;
#[cfg(test)]
use super::lookup_validation::validate_adt_lookup_descriptors;

pub(crate) fn nullary_constructor_needs_context(
    inferred: &Type,
    has_expected: bool,
    constructor: AdtConstructor<'_>,
) -> bool {
    let is_list_nil = constructor.variant.kind == super::descriptors::AdtVariantKind::ListNil;
    inferred.contains_unknown() && (has_expected == is_list_nil)
}

pub(crate) fn core_constructed_type(
    constructor: AdtConstructor<'_>,
    payloads: &[CoreType],
) -> CoreType {
    let mut args = vec![CoreType::Unknown; constructor.descriptor.type_parameters.len()];
    for (index, field) in constructor.variant.payload_fields.iter().enumerate() {
        if let Some(payload) = payloads.get(index) {
            fill_core_type_parameters(&mut args, constructor.descriptor, &field.ty, payload);
        }
    }
    core_constructed_type_from_args(constructor, &args)
}

fn canonical_descriptor_name(descriptor: &AdtDescriptor) -> String {
    let identity = descriptor.identity();
    identity
        .rsplit("::")
        .next()
        .unwrap_or(&descriptor.type_name)
        .to_string()
}

pub(crate) fn constructed_type_from_args(constructor: AdtConstructor<'_>, args: &[Type]) -> Type {
    Type::resolved_named(
        canonical_descriptor_name(constructor.descriptor),
        constructor.descriptor.identity(),
        args.to_vec(),
    )
}

pub(crate) fn refined_constructed_type_from_args(
    constructor: AdtConstructor<'_>,
    args: &[Type],
) -> Type {
    Type::resolved_variant_refinement(
        canonical_descriptor_name(constructor.descriptor),
        constructor.descriptor.identity(),
        args.to_vec(),
        vec![constructor.variant.name.clone()],
    )
}

pub(crate) fn type_matches_descriptor(ty: &Type, descriptor: &AdtDescriptor) -> bool {
    let (name, identity, args) = match ty {
        Type::Named {
            name,
            identity,
            args,
        }
        | Type::VariantRefinement {
            name,
            identity,
            args,
            ..
        } => (name, identity, args),
        _ => return false,
    };
    args.len() == descriptor.type_parameters.len()
        && crate::type_relations::same_type_identity(
            name,
            identity,
            &descriptor.type_name,
            &descriptor.identity(),
        )
}

pub(crate) fn core_constructed_type_from_args(
    constructor: AdtConstructor<'_>,
    args: &[CoreType],
) -> CoreType {
    CoreType::named(
        canonical_descriptor_name(constructor.descriptor),
        args.to_vec(),
    )
}

pub(crate) fn payload_type_with_resolved_args(
    constructor: AdtConstructor<'_>,
    payload_index: usize,
    mut resolve: impl FnMut(usize) -> Type,
) -> Option<Type> {
    let field = constructor.variant.payload_fields.get(payload_index)?;
    match &field.ty {
        super::descriptors::AdtPayloadType::TypeParameter(index) => Some(resolve(*index)),
        super::descriptors::AdtPayloadType::SelfType => Some(Type::resolved_named(
            canonical_descriptor_name(constructor.descriptor),
            constructor.descriptor.identity(),
            (0..constructor.descriptor.type_parameters.len())
                .map(resolve)
                .collect(),
        )),
        super::descriptors::AdtPayloadType::Concrete(template) => Some(
            super::unification::substitute_type_parameters_with(template, &mut |index| {
                Some(resolve(index))
            }),
        ),
    }
}

pub(crate) fn core_payload_type_with_args(
    constructor: AdtConstructor<'_>,
    args: &[CoreType],
    payload_index: usize,
) -> Option<CoreType> {
    let ty = core_constructed_type_from_args(constructor, args);
    core_payload_type(&ty, constructor, payload_index)
}

pub(crate) fn merge_type_args_from_payload(
    args: &mut [Type],
    constructor: AdtConstructor<'_>,
    payload_index: usize,
    actual: &Type,
) {
    if let Some(field) = constructor.variant.payload_fields.get(payload_index) {
        fill_type_parameters(args, constructor.descriptor, &field.ty, actual);
    }
}

pub(crate) fn visit_type_arg_contributions_from_payload(
    constructor: AdtConstructor<'_>,
    payload_index: usize,
    actual: &Type,
    mut visit: impl FnMut(usize, &Type),
) {
    let Some(field) = constructor.variant.payload_fields.get(payload_index) else {
        return;
    };
    match &field.ty {
        super::descriptors::AdtPayloadType::TypeParameter(index) => visit(*index, actual),
        super::descriptors::AdtPayloadType::SelfType => {
            let Some(actual_args) = super::unification::adt_args(actual, constructor.descriptor)
            else {
                return;
            };
            for (index, actual) in actual_args.iter().enumerate() {
                visit(index, actual);
            }
        }
        super::descriptors::AdtPayloadType::Concrete(template) => {
            super::unification::visit_type_parameter_contributions(template, actual, &mut visit);
        }
    }
}

pub(crate) fn visit_type_arg_indices_from_payload(
    constructor: AdtConstructor<'_>,
    payload_index: usize,
    mut visit: impl FnMut(usize),
) {
    let Some(field) = constructor.variant.payload_fields.get(payload_index) else {
        return;
    };
    match &field.ty {
        super::descriptors::AdtPayloadType::TypeParameter(index) => visit(*index),
        super::descriptors::AdtPayloadType::SelfType => {
            for index in 0..constructor.descriptor.type_parameters.len() {
                visit(index);
            }
        }
        super::descriptors::AdtPayloadType::Concrete(template) => {
            super::unification::visit_type_parameter_indices(template, &mut visit);
        }
    }
}

pub(crate) fn merge_type_holes(current: &mut Type, expected: &Type) {
    super::unification::merge_type_slot(current, expected);
}

pub(crate) fn merge_core_type_args_from_payload(
    args: &mut [CoreType],
    constructor: AdtConstructor<'_>,
    payload_index: usize,
    actual: &CoreType,
) {
    if let Some(field) = constructor.variant.payload_fields.get(payload_index) {
        fill_core_type_parameters(args, constructor.descriptor, &field.ty, actual);
    }
}

pub(crate) fn payload_type(
    ty: &Type,
    constructor: AdtConstructor<'_>,
    payload_index: usize,
) -> Option<Type> {
    let field = constructor.variant.payload_fields.get(payload_index)?;
    payload_type_from_args(ty, constructor.descriptor, &field.ty)
}

pub(crate) fn core_payload_type(
    ty: &CoreType,
    constructor: AdtConstructor<'_>,
    payload_index: usize,
) -> Option<CoreType> {
    let field = constructor.variant.payload_fields.get(payload_index)?;
    core_payload_type_from_args(ty, constructor.descriptor, &field.ty)
}

pub(crate) fn option_type(value: Type) -> Type {
    Type::option(value)
}

pub(crate) fn core_option_type(value: CoreType) -> CoreType {
    CoreType::named("Option", vec![value])
}

pub(crate) fn result_type(value: Type, error: Type) -> Type {
    Type::result(value, error)
}

pub(crate) fn core_result_type(value: CoreType, error: CoreType) -> CoreType {
    CoreType::named("Result", vec![value, error])
}

pub(crate) fn list_type(item: Type) -> Type {
    Type::list(item)
}

pub(crate) fn core_list_type(item: CoreType) -> CoreType {
    CoreType::named("List", vec![item])
}

pub(crate) fn option_part(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Named { identity, args, .. }
            if identity == Type::COMPILER_OPTION_IDENTITY && args.len() == 1 =>
        {
            Some(&args[0])
        }
        _ => None,
    }
}

pub(crate) fn core_option_part(ty: &CoreType) -> Option<&CoreType> {
    named_part(ty, "Option", 1)
}

pub(crate) fn result_parts(ty: &Type) -> Option<(&Type, &Type)> {
    match ty {
        Type::Named { identity, args, .. }
            if identity == Type::COMPILER_RESULT_IDENTITY && args.len() == 2 =>
        {
            Some((&args[0], &args[1]))
        }
        _ => None,
    }
}

// Propagation accepts the implemented finite Result refinements without
// erasing the success payload (which may itself carry a nominal refinement).
pub(crate) fn propagation_result_parts(ty: &Type) -> Option<(&Type, &Type)> {
    if let Some(parts) = result_parts(ty) {
        return Some(parts);
    }
    match ty {
        Type::VariantRefinement {
            identity,
            args,
            variants,
            ..
        } if identity == Type::COMPILER_RESULT_IDENTITY
            && args.len() == 2
            && !variants.is_empty()
            && variants
                .iter()
                .all(|variant| matches!(variant.as_str(), "Ok" | "Err")) =>
        {
            Some((&args[0], &args[1]))
        }
        _ => None,
    }
}

pub(crate) fn core_result_parts(ty: &CoreType) -> Option<(&CoreType, &CoreType)> {
    named_parts2(ty, "Result")
}

pub(crate) fn list_part(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Named { identity, args, .. }
            if identity == Type::COMPILER_LIST_IDENTITY && args.len() == 1 =>
        {
            Some(&args[0])
        }
        _ => None,
    }
}

pub(crate) fn core_list_part(ty: &CoreType) -> Option<&CoreType> {
    named_part(ty, "List", 1)
}

#[cfg(test)]
pub(crate) fn validate_builtin_adt_descriptors() -> Result<(), InvalidStandardSymbolCase> {
    validate_adt_lookup_descriptors("adt", &build_builtin_descriptors())
}

#[cfg(test)]
pub(super) fn raw_builtin_descriptors_for_test() -> Vec<AdtDescriptor> {
    build_builtin_descriptors()
}
