use super::*;

use crate::adt::descriptors::{AdtConstructor, AdtDescriptor, AdtVariantKind};
use crate::adt::registry::AdtRegistry;
use crate::adt::type_operations as adt;
use crate::builtin_type_syntax::BUILTIN_TYPE_SYNTAX_DESCRIPTORS;
use crate::name_recovery::{normal_use_decls, use_decl_is_recovery_candidate};
use crate::type_syntax::parse_type_annotation;

mod refinement;
mod runtime_types;
mod runtime_validation;
mod source_adts;

pub(crate) use runtime_types::{StandardRuntimeTypeKind, resolved_standard_runtime_type_kind};
pub(crate) use runtime_validation::format_neutral_schema_runtime_validation_types;
use source_adts::*;
pub(crate) use source_adts::{
    descriptor_has_source_declaration, format_neutral_schema_source_adt_descriptor,
};

use refinement::format_neutral_schema_written_constructors_are_visible;
pub(crate) use refinement::{
    format_neutral_schema_encode_field_contains_refinement,
    format_neutral_schema_encode_field_is_source_adt_candidate,
};

pub(super) fn format_neutral_schema_decode_function_signature_for_schema(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
) -> Option<FunctionSignature> {
    let schema_name = schema.name.as_ref()?;
    let decoded_type = Type::Record(format_neutral_schema_decode_record_fields_with_adts(
        module, schema, adts,
    )?);
    Some(FunctionSignature {
        alias_declaration: None,
        refused_divisor_return: false,
        lowering: crate::types::signatures::FunctionLowering::Declared,
        name: schema_decode_function_name(schema_name),
        target_name: format!(
            "{SCHEMA_NEUTRAL_DECODE_TARGET_PREFIX}{}",
            crate::schema::schema_link_name(module, schema)
        ),
        module_name: schema.module_name.clone(),
        package_name: schema.package_name.clone(),
        visibility: schema.visibility,
        type_parameters: Vec::new(),
        params: vec![decoded_type.clone()].into(),
        variadic: None,
        return_type: Type::result(decoded_type, Type::string()),
        effects: Vec::new(),
        callsite: false,
        node_id: schema.node_id,
        span: schema.span.clone(),
    })
}

pub(crate) fn format_neutral_schema_decode_record_fields(
    module: &SurfaceModule,
    schema: &SchemaDecl,
) -> Option<Vec<(String, Type)>> {
    let adts = AdtRegistry::from_module(module);
    format_neutral_schema_decode_record_fields_with_adts(module, schema, &adts)
}

fn format_neutral_schema_decode_record_fields_with_adts(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
) -> Option<Vec<(String, Type)>> {
    schema
        .fields
        .iter()
        .map(|field| {
            Some((
                field.name.clone(),
                format_neutral_schema_field_type_for_schema(module, schema, adts, &field.ty)?,
            ))
        })
        .collect()
}

pub(crate) fn format_neutral_schema_field_type_for_schema(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
    text: &str,
) -> Option<Type> {
    let traversal = if schema.visibility == Visibility::Public {
        FormatNeutralSchemaTraversal::DecodePublic
    } else {
        FormatNeutralSchemaTraversal::DecodePrivate
    };
    format_neutral_schema_field_type_for_traversal(module, schema, adts, text, traversal)
}

fn format_neutral_schema_field_type_for_traversal(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
    text: &str,
    traversal: FormatNeutralSchemaTraversal,
) -> Option<Type> {
    format_neutral_schema_resolved_field_type(
        module,
        schema,
        adts,
        text,
        traversal,
        &mut Vec::new(),
    )
}

fn format_neutral_schema_resolved_field_type(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
    text: &str,
    traversal: FormatNeutralSchemaTraversal,
    composition_stack: &mut Vec<(Option<String>, Option<String>, String)>,
) -> Option<Type> {
    if let Some(ty) = format_neutral_schema_non_composed_field_type_for_traversal(
        module, schema, adts, text, traversal,
    ) {
        return Some(ty);
    }
    if let Some(target) = schema_field_target(module, schema, text)
        && target.format.is_none()
    {
        return format_neutral_schema_composition_value_type(
            module,
            target,
            traversal,
            composition_stack,
        );
    }
    None
}

fn format_neutral_schema_non_composed_field_type_for_traversal(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
    text: &str,
    traversal: FormatNeutralSchemaTraversal,
) -> Option<Type> {
    let parsed = parse_type_annotation(text).ok()?;
    if !format_neutral_schema_written_constructors_are_visible(
        module,
        schema.module_name.as_deref(),
        schema.package_name.as_deref(),
        adts,
        &parsed,
        traversal,
    ) {
        return None;
    }
    let ty = crate::types::canonicalize_type_effects_in_owner(
        parsed,
        &normal_use_decls(module),
        &module
            .uses
            .iter()
            .filter(|use_decl| use_decl_is_recovery_candidate(module, use_decl))
            .cloned()
            .collect::<Vec<_>>(),
        schema.module_name.as_deref(),
        schema.package_name.as_deref(),
        &[],
        adts,
        &BTreeMap::new(),
    );
    if let Some(ty) = format_neutral_schema_visible_shape_type_for_schema(
        module,
        schema.module_name.as_deref(),
        schema.package_name.as_deref(),
        adts,
        &ty,
        &mut FormatNeutralSchemaTraversalState::default(),
        traversal,
    ) {
        return Some(ty);
    }
    None
}

pub(crate) fn binary_schema_anonymous_record_decode_type(text: &str) -> Option<Type> {
    let Type::Record(fields) = parse_type_annotation(text).ok()? else {
        return None;
    };
    binary_schema_anonymous_record_type(fields).map(Type::Record)
}

fn binary_schema_anonymous_record_type(fields: Vec<(String, Type)>) -> Option<Vec<(String, Type)>> {
    fields
        .into_iter()
        .map(|(name, ty)| {
            if binary_schema_anonymous_record_leaf_type(&ty).is_some() {
                return Some((name, Type::int()));
            }
            let Type::Record(fields) = ty else {
                return None;
            };
            Some((
                name,
                Type::Record(binary_schema_anonymous_record_type(fields)?),
            ))
        })
        .collect()
}

fn binary_schema_anonymous_record_leaf_type(ty: &Type) -> Option<()> {
    match ty {
        Type::Named { name, args, .. }
            if args.is_empty() && exact_width_schema_primitive(name).is_some() =>
        {
            Some(())
        }
        _ => None,
    }
}

fn format_neutral_schema_scalar_type_is_supported(name: &str, args: &[Type]) -> bool {
    args.is_empty() && matches!(name, "Int" | "Bool" | "Float" | "String")
}

fn format_neutral_schema_scalar_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Named { name, args, .. }
            if format_neutral_schema_scalar_type_is_supported(name, args)
    )
}

pub(crate) fn format_neutral_schema_encode_field_type_for_schema(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
    text: &str,
) -> Option<Type> {
    let traversal = if schema.visibility == Visibility::Public {
        FormatNeutralSchemaTraversal::EncodePublic
    } else {
        FormatNeutralSchemaTraversal::EncodePrivate
    };
    format_neutral_schema_field_type_for_traversal(module, schema, adts, text, traversal)
}

pub(super) fn format_neutral_schema_encode_record_fields(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
) -> Option<Vec<(String, Type)>> {
    schema
        .fields
        .iter()
        .map(|field| {
            let ty = format_neutral_schema_encode_field_type_for_schema(
                module, schema, adts, &field.ty,
            )?;
            Some((field.name.clone(), ty))
        })
        .collect()
}

pub(crate) fn format_neutral_schema_first_unsupported_encode_field(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
) -> Option<SchemaField> {
    if schema.format.is_some() {
        return None;
    }
    schema
        .fields
        .iter()
        .find(|field| {
            let declaration_diagnostic_exists =
                format_neutral_schema_field_type_for_schema(module, schema, adts, &field.ty)
                    .is_none()
                    && format_neutral_schema_encode_field_is_source_adt_candidate(
                        module, schema, adts, &field.ty,
                    );
            !declaration_diagnostic_exists
                && format_neutral_schema_encode_field_type_for_schema(
                    module, schema, adts, &field.ty,
                )
                .is_none()
        })
        .cloned()
}

#[derive(Clone, PartialEq, Eq)]
struct FormatNeutralSchemaAdtFrame {
    package_name: Option<String>,
    module_name: Option<String>,
    type_name: String,
    type_arguments: Vec<Type>,
}

#[derive(Default)]
struct FormatNeutralSchemaTraversalState {
    stack: Vec<FormatNeutralSchemaAdtFrame>,
    stack_cacheable: Vec<bool>,
    completed: Vec<(FormatNeutralSchemaAdtFrame, bool)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FormatNeutralSchemaTraversal {
    DecodePrivate,
    DecodePublic,
    EncodePrivate,
    EncodePublic,
}

impl FormatNeutralSchemaTraversal {
    fn permits_private_variants(self) -> bool {
        matches!(self, Self::DecodePrivate | Self::EncodePrivate)
    }

    fn is_decode(self) -> bool {
        matches!(self, Self::DecodePrivate | Self::DecodePublic)
    }
}

fn format_neutral_schema_composed_field_target<'a>(
    module: &'a SurfaceModule,
    schema: &SchemaDecl,
    adts: &AdtRegistry,
    text: &str,
    traversal: FormatNeutralSchemaTraversal,
) -> Option<&'a SchemaDecl> {
    if format_neutral_schema_non_composed_field_type_for_traversal(
        module, schema, adts, text, traversal,
    )
    .is_some()
    {
        return None;
    }
    schema_field_target(module, schema, text)
}

fn format_neutral_schema_composition_value_type(
    module: &SurfaceModule,
    schema: &SchemaDecl,
    traversal: FormatNeutralSchemaTraversal,
    stack: &mut Vec<(Option<String>, Option<String>, String)>,
) -> Option<Type> {
    let key = (
        schema.package_name.clone(),
        schema.module_name.clone(),
        schema.name.clone()?,
    );
    if stack.contains(&key) {
        return None;
    }
    stack.push(key);
    let adts = AdtRegistry::from_module(module);
    let mut fields = Vec::new();
    for field in &schema.fields {
        let ty = format_neutral_schema_resolved_field_type(
            module, schema, &adts, &field.ty, traversal, stack,
        )?;
        fields.push((field.name.clone(), ty));
    }
    stack.pop();
    Some(Type::Record(fields))
}

fn format_neutral_schema_visible_shape_type_for_schema(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    ty: &Type,
    state: &mut FormatNeutralSchemaTraversalState,
    traversal: FormatNeutralSchemaTraversal,
) -> Option<Type> {
    match ty {
        Type::Named {
            name,
            identity,
            args,
        } => format_neutral_schema_named_visible_shape_type(
            (module, current_module, current_package, adts, traversal),
            ty,
            name,
            identity,
            args,
            state,
        ),
        Type::VariantRefinement { .. } => format_neutral_schema_source_adt_type(
            module,
            current_module,
            current_package,
            adts,
            ty,
            state,
            traversal,
        ),
        Type::Record(fields) => Some(Type::Record(
            fields
                .iter()
                .map(|(name, field_ty)| {
                    Some((
                        name.clone(),
                        format_neutral_schema_visible_shape_type_for_schema(
                            module,
                            current_module,
                            current_package,
                            adts,
                            field_ty,
                            state,
                            traversal,
                        )?,
                    ))
                })
                .collect::<Option<Vec<_>>>()?,
        )),
        _ => None,
    }
}

type FormatNeutralSchemaContext<'a> = (
    &'a SurfaceModule,
    Option<&'a str>,
    Option<&'a str>,
    &'a AdtRegistry,
    FormatNeutralSchemaTraversal,
);

fn format_neutral_schema_named_visible_shape_type(
    context: FormatNeutralSchemaContext<'_>,
    ty: &Type,
    name: &str,
    identity: &str,
    args: &[Type],
    state: &mut FormatNeutralSchemaTraversalState,
) -> Option<Type> {
    let (module, current_module, current_package, adts, traversal) = context;
    let standard_kind =
        resolved_standard_runtime_type_kind(module, current_module, current_package, adts, ty);
    match (standard_kind, args) {
        (
            Some(
                StandardRuntimeTypeKind::List
                | StandardRuntimeTypeKind::Vec
                | StandardRuntimeTypeKind::Option,
            ),
            [item],
        ) => Some(Type::resolved_named(
            name,
            identity,
            vec![format_neutral_schema_visible_shape_type_for_schema(
                module,
                current_module,
                current_package,
                adts,
                item,
                state,
                traversal,
            )?],
        )),
        (Some(StandardRuntimeTypeKind::Dict), [key, value])
            if resolved_standard_runtime_type_kind(
                module,
                current_module,
                current_package,
                adts,
                key,
            ) == Some(StandardRuntimeTypeKind::String) =>
        {
            Some(Type::resolved_named(
                name,
                identity,
                vec![
                    key.clone(),
                    format_neutral_schema_visible_shape_type_for_schema(
                        module,
                        current_module,
                        current_package,
                        adts,
                        value,
                        state,
                        traversal,
                    )?,
                ],
            ))
        }
        (Some(StandardRuntimeTypeKind::Result), [ok, error]) => Some(Type::resolved_named(
            name,
            identity,
            vec![
                format_neutral_schema_visible_shape_type_for_schema(
                    module,
                    current_module,
                    current_package,
                    adts,
                    ok,
                    state,
                    traversal,
                )?,
                format_neutral_schema_visible_shape_type_for_schema(
                    module,
                    current_module,
                    current_package,
                    adts,
                    error,
                    state,
                    traversal,
                )?,
            ],
        )),
        _ if format_neutral_schema_scalar_type(ty) => Some(ty.clone()),
        _ => format_neutral_schema_source_adt_type(
            module,
            current_module,
            current_package,
            adts,
            ty,
            state,
            traversal,
        ),
    }
}
