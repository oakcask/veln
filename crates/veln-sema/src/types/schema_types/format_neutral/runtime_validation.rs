use super::*;
use std::collections::HashMap;

type RuntimeValidationMemoKey = (String, Type);
type RuntimeValidationMemo = HashMap<RuntimeValidationMemoKey, Option<(Type, bool)>>;
type RuntimeValidationAdtStack = Vec<(String, Vec<Type>, Type)>;

pub(crate) fn format_neutral_schema_runtime_validation_types(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
) -> Option<(Type, Type)> {
    let mut completed_adts = HashMap::new();
    let (erased, refined, has_validation) = format_neutral_schema_runtime_validation_types_inner(
        module,
        schema,
        adts,
        &mut Vec::new(),
        &mut completed_adts,
    )?;
    has_validation.then_some((erased, refined))
}

fn format_neutral_schema_runtime_validation_types_inner(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
    composition_stack: &mut Vec<(Option<String>, Option<String>, String)>,
    completed_adts: &mut RuntimeValidationMemo,
) -> Option<(Type, Type, bool)> {
    if schema.format.is_some() {
        return None;
    }
    let key = (
        schema.package_name.clone(),
        schema.module_name.clone(),
        schema.name.clone()?,
    );
    if composition_stack.contains(&key) {
        return None;
    }
    composition_stack.push(key);
    let mut erased_fields = Vec::with_capacity(schema.fields.len());
    let mut refined_fields = Vec::with_capacity(schema.fields.len());
    let mut has_validation = !schema.validations.is_empty()
        || schema
            .fields
            .iter()
            .any(|field| field.where_clause.is_some());
    for field in &schema.fields {
        let refined =
            format_neutral_schema_encode_field_type_for_schema(module, schema, adts, &field.ty)?;
        let (erased, field_has_validation) = runtime_validation_field_type(
            module,
            schema,
            adts,
            field,
            &refined,
            composition_stack,
            completed_adts,
        )?;
        has_validation |= field_has_validation;
        erased_fields.push((field.name.clone(), erased));
        refined_fields.push((field.name.clone(), refined));
    }
    composition_stack.pop();
    Some((
        Type::Record(erased_fields),
        Type::Record(refined_fields),
        has_validation,
    ))
}

fn format_neutral_runtime_validation_type(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    ty: &Type,
    adt_stack: &mut RuntimeValidationAdtStack,
    completed_adts: &mut RuntimeValidationMemo,
) -> Option<(Type, bool)> {
    match ty {
        Type::VariantRefinement {
            name,
            identity,
            args,
            unresolved_alternatives,
            ..
        } if unresolved_alternatives.is_empty() => {
            if format_neutral_runtime_validation_type_is_source_adt(
                module,
                current_module,
                current_package,
                adts,
                ty,
            ) {
                return format_neutral_runtime_validation_source_adt_type(
                    module,
                    current_module,
                    current_package,
                    adts,
                    ty,
                    adt_stack,
                    completed_adts,
                );
            }
            if format_neutral_runtime_validation_type_is_inaccessible_source_adt(
                module,
                current_module,
                current_package,
                adts,
                ty,
            ) {
                return None;
            }
            args.iter()
                .all(|arg| !arg.contains_variant_refinement())
                .then(|| {
                    (
                        Type::resolved_named(name.clone(), identity.clone(), args.to_vec()),
                        true,
                    )
                })
        }
        Type::Record(fields) => format_neutral_runtime_validation_record_type(
            module,
            current_module,
            current_package,
            adts,
            fields,
            adt_stack,
            completed_adts,
        ),
        Type::Named { .. } => format_neutral_runtime_validation_named_type(
            module,
            current_module,
            current_package,
            adts,
            ty,
            adt_stack,
            completed_adts,
        ),
        _ if !ty.contains_variant_refinement() => Some((ty.clone(), false)),
        _ => None,
    }
}

fn format_neutral_runtime_validation_record_type(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    fields: &[(String, Type)],
    adt_stack: &mut RuntimeValidationAdtStack,
    completed_adts: &mut RuntimeValidationMemo,
) -> Option<(Type, bool)> {
    let mut erased_fields = Vec::with_capacity(fields.len());
    let mut has_refinement = false;
    for (name, field_ty) in fields {
        let (erased, field_has_refinement) = format_neutral_runtime_validation_type(
            module,
            current_module,
            current_package,
            adts,
            field_ty,
            adt_stack,
            completed_adts,
        )?;
        erased_fields.push((name.clone(), erased));
        has_refinement |= field_has_refinement;
    }
    Some((Type::Record(erased_fields), has_refinement))
}

fn format_neutral_runtime_validation_named_type(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    ty: &Type,
    adt_stack: &mut RuntimeValidationAdtStack,
    completed_adts: &mut RuntimeValidationMemo,
) -> Option<(Type, bool)> {
    let Type::Named {
        name,
        identity,
        args,
    } = ty
    else {
        return None;
    };
    let Some(kind) =
        resolved_standard_runtime_type_kind(module, current_module, current_package, adts, ty)
    else {
        if format_neutral_runtime_validation_type_is_source_adt(
            module,
            current_module,
            current_package,
            adts,
            ty,
        ) {
            return format_neutral_runtime_validation_source_adt_type(
                module,
                current_module,
                current_package,
                adts,
                ty,
                adt_stack,
                completed_adts,
            );
        }
        if format_neutral_runtime_validation_type_is_inaccessible_source_adt(
            module,
            current_module,
            current_package,
            adts,
            ty,
        ) {
            return None;
        }
        return (!ty.contains_variant_refinement()).then(|| (ty.clone(), false));
    };
    if !kind.is_container() {
        return Some((ty.clone(), false));
    }
    if kind == StandardRuntimeTypeKind::Dict
        && resolved_standard_runtime_type_kind(
            module,
            current_module,
            current_package,
            adts,
            &args[0],
        ) != Some(StandardRuntimeTypeKind::String)
    {
        return None;
    }
    let mut erased_args = Vec::with_capacity(args.len());
    let mut has_refinement = false;
    for arg in args {
        let (erased, arg_has_refinement) = format_neutral_runtime_validation_type(
            module,
            current_module,
            current_package,
            adts,
            arg,
            adt_stack,
            completed_adts,
        )?;
        erased_args.push(erased);
        has_refinement |= arg_has_refinement;
    }
    Some((
        Type::resolved_named(name.clone(), identity.clone(), erased_args),
        has_refinement,
    ))
}

fn format_neutral_runtime_validation_type_is_source_adt(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    ty: &Type,
) -> bool {
    format_neutral_schema_source_adt_descriptor(module, current_module, current_package, adts, ty)
        .is_some_and(|descriptor| descriptor_has_source_declaration(adts, descriptor))
}

fn format_neutral_runtime_validation_type_is_inaccessible_source_adt(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    ty: &Type,
) -> bool {
    adts.descriptor_for_type(ty)
        .is_some_and(|descriptor| descriptor_has_source_declaration(adts, descriptor))
        && format_neutral_schema_source_adt_descriptor(
            module,
            current_module,
            current_package,
            adts,
            ty,
        )
        .is_none()
}

fn format_neutral_runtime_validation_source_adt_type(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    ty: &Type,
    adt_stack: &mut RuntimeValidationAdtStack,
    completed_adts: &mut RuntimeValidationMemo,
) -> Option<(Type, bool)> {
    let descriptor = format_neutral_schema_source_adt_descriptor(
        module,
        current_module,
        current_package,
        adts,
        ty,
    )?;
    if !runtime_validation_source_adt_is_eligible(adts, descriptor, current_module, current_package)
    {
        return None;
    }
    let memo_key = (descriptor.identity(), ty.clone());
    if let Some(completed) = completed_adts.get(&memo_key) {
        return completed.clone();
    }
    let args = match ty {
        Type::Named { args, .. } | Type::VariantRefinement { args, .. } => args,
        _ => return None,
    };
    let erased_args = format_neutral_runtime_validation_source_adt_args(
        module,
        current_module,
        current_package,
        adts,
        args,
        adt_stack,
        completed_adts,
    )?;
    let erased = Type::resolved_named(
        descriptor.type_name.clone(),
        descriptor.identity(),
        erased_args,
    );
    let identity = descriptor.identity();
    if let Some((_, active_args, active_erased)) = adt_stack
        .iter()
        .rev()
        .find(|(active_identity, _, _)| active_identity == &identity)
    {
        return (active_args == args).then_some((active_erased.clone(), false));
    }
    adt_stack.push((identity, args.to_vec(), erased.clone()));
    let result = format_neutral_runtime_validation_source_adt_payload_has_refinement(
        module,
        current_module,
        current_package,
        adts,
        ty,
        adt_stack,
        completed_adts,
    )
    .map(|payload_has_refinement| {
        (
            erased,
            matches!(ty, Type::VariantRefinement { .. }) || payload_has_refinement,
        )
    });
    adt_stack.pop();
    completed_adts.insert(memo_key, result.clone());
    result
}

fn runtime_validation_source_adt_is_eligible(
    adts: &AdtRegistry,
    descriptor: &AdtDescriptor,
    current_module: Option<&str>,
    current_package: Option<&str>,
) -> bool {
    if !descriptor_has_source_declaration(adts, descriptor)
        || matches!(
            descriptor.type_name.as_str(),
            "Option" | "Result" | "List" | "Vec" | "Dict" | "String"
        )
    {
        return false;
    }
    let descriptor_is_local = descriptor.module_name.as_deref() == current_module
        && descriptor.package_name.as_deref() == current_package;
    descriptor_is_local
        || descriptor
            .variants
            .iter()
            .all(|variant| variant.visibility == Visibility::Public)
}

fn format_neutral_runtime_validation_source_adt_args(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    args: &[Type],
    adt_stack: &mut RuntimeValidationAdtStack,
    completed_adts: &mut RuntimeValidationMemo,
) -> Option<Vec<Type>> {
    args.iter()
        .map(|arg| {
            format_neutral_runtime_validation_type(
                module,
                current_module,
                current_package,
                adts,
                arg,
                adt_stack,
                completed_adts,
            )
            .map(|(erased, _)| erased)
        })
        .collect()
}

fn format_neutral_runtime_validation_source_adt_payload_has_refinement(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    ty: &Type,
    adt_stack: &mut RuntimeValidationAdtStack,
    completed_adts: &mut RuntimeValidationMemo,
) -> Option<bool> {
    let descriptor = format_neutral_schema_source_adt_descriptor(
        module,
        current_module,
        current_package,
        adts,
        ty,
    )?;
    let mut payload_has_refinement = false;
    for variant in &descriptor.variants {
        for index in 0..variant.payload_fields.len() {
            let payload_ty = adt::payload_type(
                ty,
                AdtConstructor {
                    descriptor,
                    variant,
                },
                index,
            )?;
            let (_, has_refinement) = format_neutral_runtime_validation_type(
                module,
                current_module,
                current_package,
                adts,
                &payload_ty,
                adt_stack,
                completed_adts,
            )?;
            payload_has_refinement |= has_refinement;
        }
    }
    Some(payload_has_refinement)
}

fn runtime_validation_field_type(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
    field: &SchemaField,
    refined: &Type,
    composition_stack: &mut Vec<(Option<String>, Option<String>, String)>,
    completed_adts: &mut RuntimeValidationMemo,
) -> Option<(Type, bool)> {
    let traversal = if schema.visibility == Visibility::Public {
        FormatNeutralSchemaTraversal::EncodePublic
    } else {
        FormatNeutralSchemaTraversal::EncodePrivate
    };
    let erased = if let Some(child) =
        format_neutral_schema_composed_field_target(module, schema, adts, &field.ty, traversal)
    {
        let (child_erased, child_refined, child_has_validation) =
            format_neutral_schema_runtime_validation_types_inner(
                module,
                child,
                adts,
                composition_stack,
                completed_adts,
            )?;
        if &child_refined != refined {
            return None;
        }
        (child_erased, child_has_validation)
    } else {
        let (erased, field_has_refinement) = format_neutral_runtime_validation_type(
            module,
            schema.module_name.as_deref(),
            schema.package_name.as_deref(),
            adts,
            refined,
            &mut Vec::new(),
            completed_adts,
        )?;
        (erased, field_has_refinement)
    };
    Some(erased)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_fallback_rejects_nested_callable_refinements_without_erasing_them() {
        let source = veln_source::SourceFile::new("main.veln", "");
        let module = veln_ast::lower_surface_ast(&veln_syntax::parse(&source).tree);
        let adts = AdtRegistry::from_module(&module);
        let refined = Type::variant_refinement("State", Vec::new(), vec!["Ready".to_string()]);
        for leaf in [Type::Unknown, Type::int(), refined] {
            for nested in [
                leaf.clone(),
                Type::named("Wrapper", vec![leaf.clone()]),
                Type::Record(vec![("value".to_string(), leaf.clone())]),
            ] {
                for position in 0..3 {
                    let mut callback = Type::Function {
                        params: vec![Type::int()].into(),
                        variadic: Some(Box::new(Type::int())),
                        return_type: Box::new(Type::int()),
                        effects: Vec::new(),
                    };
                    let Type::Function {
                        params,
                        variadic,
                        return_type,
                        ..
                    } = &mut callback
                    else {
                        unreachable!()
                    };
                    match position {
                        0 => params[0] = nested.clone(),
                        1 => *variadic = Some(Box::new(nested.clone())),
                        _ => **return_type = nested.clone(),
                    }
                    let result = format_neutral_runtime_validation_type(
                        &module,
                        None,
                        None,
                        &adts,
                        &callback,
                        &mut Vec::new(),
                        &mut HashMap::new(),
                    );
                    let expected = if matches!(leaf, Type::VariantRefinement { .. }) {
                        None
                    } else {
                        Some((callback.clone(), false))
                    };
                    assert_eq!(result, expected, "callback: {}", callback.render());
                }
            }
        }
    }
}
