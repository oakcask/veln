use super::*;

pub(super) fn format_neutral_schema_source_adt_type(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    ty: &Type,
    state: &mut FormatNeutralSchemaTraversalState,
    traversal: FormatNeutralSchemaTraversal,
) -> Option<Type> {
    let descriptor = format_neutral_schema_source_adt_descriptor(
        module,
        current_module,
        current_package,
        adts,
        ty,
    )?;
    if !format_neutral_schema_refinement_variants_are_visible(
        ty,
        descriptor,
        current_module,
        current_package,
        traversal,
    ) {
        return None;
    }
    let descriptor_ty = format_neutral_schema_descriptor_type(ty, descriptor);
    let type_arguments = match &descriptor_ty {
        Type::Named { args, .. } | Type::VariantRefinement { args, .. } => args,
        _ => return None,
    };
    let frame = FormatNeutralSchemaAdtFrame {
        package_name: descriptor.package_name.clone(),
        module_name: descriptor.module_name.clone(),
        type_name: descriptor.type_name.clone(),
        type_arguments: type_arguments.to_vec(),
    };
    if let Some(result) = format_neutral_schema_prior_adt_traversal_result(
        (module, current_module, current_package, adts, traversal),
        descriptor,
        &descriptor_ty,
        type_arguments,
        &frame,
        state,
    ) {
        return result;
    }
    state.stack.push(frame.clone());
    state.stack_cacheable.push(true);
    let supported = format_neutral_schema_adt_payloads_are_supported(
        module,
        adts,
        descriptor,
        &descriptor_ty,
        state,
        traversal,
    );
    state.stack.pop();
    if state
        .stack_cacheable
        .pop()
        .expect("ADT traversal cacheability should match the active stack")
    {
        state.completed.push((frame, supported));
    }
    supported.then_some(descriptor_ty)
}

pub(super) fn format_neutral_schema_refinement_variants_are_visible(
    ty: &Type,
    descriptor: &AdtDescriptor,
    current_module: Option<&str>,
    current_package: Option<&str>,
    traversal: FormatNeutralSchemaTraversal,
) -> bool {
    let Type::VariantRefinement { variants, .. } = ty else {
        return true;
    };
    variants.iter().all(|selected| {
        descriptor.variants.iter().any(|variant| {
            variant.name == *selected
                && (variant.visibility == Visibility::Public
                    || traversal.permits_private_variants()
                        && descriptor.module_name.as_deref() == current_module
                        && descriptor.package_name.as_deref() == current_package)
        })
    })
}

fn format_neutral_schema_prior_adt_traversal_result(
    context: FormatNeutralSchemaContext<'_>,
    descriptor: &AdtDescriptor,
    descriptor_ty: &Type,
    type_arguments: &[Type],
    frame: &FormatNeutralSchemaAdtFrame,
    state: &mut FormatNeutralSchemaTraversalState,
) -> Option<Option<Type>> {
    let (module, _, _, adts, traversal) = context;
    if let Some((_, supported)) = state.completed.iter().find(|(key, _)| key == frame) {
        return Some((*supported).then(|| descriptor_ty.clone()));
    }
    if let Some(index) = state.stack.iter().position(|active| active == frame) {
        state.stack_cacheable[index + 1..].fill(false);
        return Some(Some(descriptor_ty.clone()));
    }
    let recursive_index = state.stack.iter().position(|active| {
        active.module_name == frame.module_name
            && active.type_name == frame.type_name
            && active.package_name == frame.package_name
    })?;
    state.stack_cacheable[recursive_index + 1..].fill(false);
    if traversal.is_decode() {
        return Some(Some(descriptor_ty.clone()));
    }
    Some(
        type_arguments
            .iter()
            .all(|arg| {
                format_neutral_schema_visible_shape_type_for_schema(
                    module,
                    descriptor.module_name.as_deref(),
                    descriptor.package_name.as_deref(),
                    adts,
                    arg,
                    state,
                    traversal,
                )
                .is_some()
            })
            .then(|| descriptor_ty.clone()),
    )
}

fn format_neutral_schema_adt_payloads_are_supported(
    module: &SurfaceModule,
    adts: &AdtRegistry,
    descriptor: &AdtDescriptor,
    descriptor_ty: &Type,
    state: &mut FormatNeutralSchemaTraversalState,
    traversal: FormatNeutralSchemaTraversal,
) -> bool {
    descriptor.variants.iter().all(|variant| {
        variant
            .payload_fields
            .iter()
            .enumerate()
            .all(|(index, _field)| {
                let Some(payload_ty) = adt::payload_type(
                    descriptor_ty,
                    AdtConstructor {
                        descriptor,
                        variant,
                    },
                    index,
                ) else {
                    return false;
                };
                format_neutral_schema_visible_shape_type_for_schema(
                    module,
                    descriptor.module_name.as_deref(),
                    descriptor.package_name.as_deref(),
                    adts,
                    &payload_ty,
                    state,
                    traversal,
                )
                .is_some()
            })
    })
}

pub(super) fn format_neutral_schema_descriptor_type(ty: &Type, descriptor: &AdtDescriptor) -> Type {
    match ty {
        Type::Named { args, .. } => Type::resolved_named(
            descriptor.type_name.clone(),
            descriptor.identity(),
            args.to_vec(),
        ),
        Type::VariantRefinement {
            args,
            variants,
            unresolved_alternatives,
            ..
        } if unresolved_alternatives.is_empty() => Type::resolved_variant_refinement_shared(
            descriptor.type_name.clone(),
            descriptor.identity(),
            args.to_vec(),
            Arc::clone(variants),
        ),
        _ => ty.clone(),
    }
}

pub(crate) fn format_neutral_schema_source_adt_descriptor<'a>(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &'a AdtRegistry,
    ty: &Type,
) -> Option<&'a AdtDescriptor> {
    let has_resolved_identity = matches!(
        ty,
        Type::Named { name, identity, .. } | Type::VariantRefinement { name, identity, .. }
            if identity != name
    );
    if let Some(descriptor) = adts.descriptor_for_type(ty)
        && ((descriptor.module_name.is_none() && descriptor.package_name.is_none())
            || (descriptor.module_name.as_deref() == current_module
                && descriptor.package_name.as_deref() == current_package)
            || (has_resolved_identity && descriptor.visibility == Visibility::Public))
        && format_neutral_schema_descriptor_supports_type(adts, descriptor, ty)
    {
        return Some(descriptor);
    }
    let (name, args) = match ty {
        Type::Named { name, args, .. } | Type::VariantRefinement { name, args, .. } => (name, args),
        _ => return None,
    };
    let segments = name.split("::").collect::<Vec<_>>();
    match segments.as_slice() {
        [local_name] => format_neutral_schema_local_adt_descriptor(
            current_module,
            current_package,
            adts,
            ty,
            local_name,
            args,
        ),
        [_, .., type_name] => format_neutral_schema_imported_adt_descriptor(
            module,
            (current_module, current_package),
            adts,
            ty,
            &segments[..segments.len() - 1],
            type_name,
            args.len(),
        ),
        _ => None,
    }
}

fn format_neutral_schema_descriptor_supports_type(
    adts: &AdtRegistry,
    descriptor: &AdtDescriptor,
    ty: &Type,
) -> bool {
    !matches!(ty, Type::VariantRefinement { .. })
        || descriptor_has_source_declaration(adts, descriptor)
}

fn format_neutral_schema_local_adt_descriptor<'a>(
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &'a AdtRegistry,
    ty: &Type,
    local_name: &str,
    args: &[Type],
) -> Option<&'a AdtDescriptor> {
    adts.descriptors().iter().rev().find(|descriptor| {
        descriptor.type_name == local_name
            && descriptor.module_name.as_deref() == current_module
            && descriptor.package_name.as_deref() == current_package
            && descriptor.type_parameters.len() == args.len()
            && format_neutral_schema_descriptor_supports_type(adts, descriptor, ty)
    })
}

fn format_neutral_schema_imported_adt_descriptor<'a>(
    module: &SurfaceModule,
    owner: (Option<&str>, Option<&str>),
    adts: &'a AdtRegistry,
    ty: &Type,
    import_segments: &[&str],
    type_name: &str,
    argument_count: usize,
) -> Option<&'a AdtDescriptor> {
    let import_path = import_segments
        .iter()
        .map(|segment| (*segment).to_string())
        .collect::<Vec<_>>();
    let use_decl = normal_imported_use_for_path_in_owner(module, &import_path, owner.0, owner.1)?;
    let target = use_decl.resolved_target();
    adts.descriptors().iter().rev().find(|descriptor| {
        descriptor.type_name == type_name
            && descriptor.module_name.as_deref() == Some(target.module.as_str())
            && descriptor.package_name == target.package
            && descriptor.type_parameters.len() == argument_count
            && descriptor.visibility == Visibility::Public
            && format_neutral_schema_descriptor_supports_type(adts, descriptor, ty)
    })
}

pub(crate) fn descriptor_has_source_declaration(
    adts: &AdtRegistry,
    descriptor: &AdtDescriptor,
) -> bool {
    adts.declaration_span(descriptor).is_some()
        || adts
            .terminal_descriptor_for_alias(descriptor)
            .is_some_and(|terminal| adts.declaration_span(terminal).is_some())
}
