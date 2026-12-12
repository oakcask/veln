use super::*;

pub(super) fn push_schema_type_reference_diagnostics(
    module: &SurfaceModule,
    owner: (
        Option<&str>,
        Option<&str>,
        Option<&crate::types::TypeParameterIdentityContext<'_>>,
    ),
    annotation: &str,
    node_id: String,
    span: SourceSpan,
    use_kind: &'static str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Ok(ty) = parse_type_annotation(annotation) else {
        return;
    };
    let mut schemas = Vec::new();
    collect_schema_type_references(module, owner.0, owner.1, &ty, owner.2, &mut schemas);
    for schema in schemas {
        diagnostics.push(schema_type_reference_diagnostic(
            schema,
            node_id.clone(),
            span.clone(),
            use_kind,
        ));
    }
    let mut primitives = Vec::new();
    collect_exact_width_schema_primitive_references(&ty, &mut primitives);
    for primitive in primitives {
        diagnostics.push(exact_width_schema_primitive_diagnostic(
            primitive,
            None,
            None,
            node_id.clone(),
            span.clone(),
            use_kind,
        ));
    }
    let mut lowercase_primitives = Vec::new();
    collect_lowercase_schema_primitive_references(&ty, &mut lowercase_primitives);
    for primitive in lowercase_primitives {
        diagnostics.push(lowercase_schema_primitive_position_diagnostic(
            primitive,
            None,
            None,
            node_id.clone(),
            span.clone(),
            use_kind,
        ));
    }
}

// Share the schema-only position rule with non-diagnostic annotation queries.
// AST type paths omit some compiler-known primitive spellings, so checking only
// those paths would miss a nested UInt8 even though it has a parsed type shape.
pub(crate) fn annotation_has_schema_primitive(ty: &Type) -> bool {
    let mut primitives = Vec::new();
    collect_exact_width_schema_primitive_references(ty, &mut primitives);
    if !primitives.is_empty() {
        return true;
    }
    collect_lowercase_schema_primitive_references(ty, &mut primitives);
    !primitives.is_empty()
}

pub(super) fn collect_schema_type_references<'a>(
    module: &'a SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    ty: &Type,
    type_parameters: Option<&crate::types::TypeParameterIdentityContext<'_>>,
    schemas: &mut Vec<&'a SchemaDecl>,
) {
    match ty {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => {}
        Type::Named { name, args, .. } | Type::VariantRefinement { name, args, .. } => {
            if !name.contains("::")
                && type_parameters.is_some_and(|parameters| parameters.ordinal(name).is_some())
            {
                // A declaration-owned rigid parameter resolves in the type
                // namespace before a same-spelled schema is considered.
            } else if let Some(schema) =
                schema_for_type_name(module, current_module, current_package, name)
            {
                schemas.push(schema);
            }
            for arg in args {
                collect_schema_type_references(
                    module,
                    current_module,
                    current_package,
                    arg,
                    type_parameters,
                    schemas,
                );
            }
        }
        Type::Record(fields) => {
            for (_, field_ty) in fields {
                collect_schema_type_references(
                    module,
                    current_module,
                    current_package,
                    field_ty,
                    type_parameters,
                    schemas,
                );
            }
        }
        Type::Function {
            params,
            return_type,
            ..
        } => {
            for param in params {
                collect_schema_type_references(
                    module,
                    current_module,
                    current_package,
                    param,
                    type_parameters,
                    schemas,
                );
            }
            collect_schema_type_references(
                module,
                current_module,
                current_package,
                return_type,
                type_parameters,
                schemas,
            );
        }
        Type::Unknown => {}
    }
}

pub(super) fn collect_exact_width_schema_primitive_references<'a>(
    ty: &'a Type,
    primitives: &mut Vec<&'a str>,
) {
    match ty {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => {}
        Type::Named { name, args, .. } | Type::VariantRefinement { name, args, .. } => {
            if let Some(primitive) = exact_width_binary_primitive_name(name) {
                primitives.push(primitive);
            }
            for arg in args {
                collect_exact_width_schema_primitive_references(arg, primitives);
            }
        }
        Type::Record(fields) => {
            for (_, field_ty) in fields {
                collect_exact_width_schema_primitive_references(field_ty, primitives);
            }
        }
        Type::Function {
            params,
            return_type,
            ..
        } => {
            for param in params {
                collect_exact_width_schema_primitive_references(param, primitives);
            }
            collect_exact_width_schema_primitive_references(return_type, primitives);
        }
        Type::Unknown => {}
    }
}

pub(super) fn collect_lowercase_schema_primitive_references<'a>(
    ty: &'a Type,
    primitives: &mut Vec<&'a str>,
) {
    match ty {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => {}
        Type::Named { name, args, .. } | Type::VariantRefinement { name, args, .. } => {
            if lowercase_schema_primitive(name).is_some() {
                primitives.push(name);
            }
            for arg in args {
                collect_lowercase_schema_primitive_references(arg, primitives);
            }
        }
        Type::Record(fields) => {
            for (_, field_ty) in fields {
                collect_lowercase_schema_primitive_references(field_ty, primitives);
            }
        }
        Type::Function {
            params,
            return_type,
            ..
        } => {
            for param in params {
                collect_lowercase_schema_primitive_references(param, primitives);
            }
            collect_lowercase_schema_primitive_references(return_type, primitives);
        }
        Type::Unknown => {}
    }
}

pub(in crate::analysis) fn lowercase_schema_primitive_diagnostic(
    primitive: &str,
    schema: Option<&SchemaDecl>,
    field: Option<&SchemaField>,
    node_id: String,
    span: SourceSpan,
    reason: LowercaseSchemaPrimitiveError,
) -> Diagnostic {
    let reason_text = match reason {
        LowercaseSchemaPrimitiveError::MissingWidth => "missing_width",
        LowercaseSchemaPrimitiveError::UnknownEndian => "unknown_endian",
        LowercaseSchemaPrimitiveError::MissingEndian => "missing_endian",
        LowercaseSchemaPrimitiveError::RedundantEndian => "redundant_endian",
        LowercaseSchemaPrimitiveError::UnsupportedWidth => "unsupported_width",
        LowercaseSchemaPrimitiveError::ReservesValue => "reserves_value",
    };
    let message = match reason {
        LowercaseSchemaPrimitiveError::MissingWidth => {
            format!("binary schema primitive `{primitive}` must specify a width")
        }
        LowercaseSchemaPrimitiveError::UnknownEndian => {
            format!(
                "binary schema primitive `{primitive}` must end with `be` or `le` when it specifies byte order"
            )
        }
        LowercaseSchemaPrimitiveError::MissingEndian => {
            format!("binary schema primitive `{primitive}` requires byte order suffix `be` or `le`")
        }
        LowercaseSchemaPrimitiveError::RedundantEndian => {
            format!("binary schema primitive `{primitive}` must not specify byte order")
        }
        LowercaseSchemaPrimitiveError::UnsupportedWidth => {
            format!("binary schema primitive `{primitive}` uses an unsupported width")
        }
        LowercaseSchemaPrimitiveError::ReservesValue => {
            format!(
                "binary schema primitive `{primitive}` requires `reserves` value to be a literal non-negative integer"
            )
        }
    };
    lowercase_schema_primitive_diagnostic_with_message(
        primitive,
        schema,
        field,
        node_id,
        span,
        reason_text,
        message,
    )
}

pub(in crate::analysis) fn lowercase_schema_primitive_position_diagnostic(
    primitive: &str,
    schema: Option<&SchemaDecl>,
    field: Option<&SchemaField>,
    node_id: String,
    span: SourceSpan,
    reason: &'static str,
) -> Diagnostic {
    let message = match reason {
        "repeat_payload" => format!(
            "binary schema primitive `{primitive}` is not yet supported in `Repeat` payload positions"
        ),
        "dispatch_payload" => format!(
            "binary schema primitive `{primitive}` is not yet supported in dispatch payload positions"
        ),
        _ => format!(
            "binary schema primitive `{primitive}` can only be used in a `format binary` schema field"
        ),
    };
    lowercase_schema_primitive_diagnostic_with_message(
        primitive, schema, field, node_id, span, reason, message,
    )
}

pub(super) fn lowercase_schema_primitive_diagnostic_with_message(
    primitive: &str,
    schema: Option<&SchemaDecl>,
    field: Option<&SchemaField>,
    node_id: String,
    span: SourceSpan,
    reason: &'static str,
    message: String,
) -> Diagnostic {
    let details = schema_primitive_details(primitive, schema, field, node_id, reason);
    Diagnostic::new(
        "schema.lowercase_primitive",
        Severity::Error,
        DiagnosticKind::Type,
        message,
        Some(span),
        JsonValue::object(details),
    )
}

pub(super) fn schema_for_type_name<'a>(
    module: &'a SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    name: &str,
) -> Option<&'a SchemaDecl> {
    let segments = name.split("::").map(str::to_string).collect::<Vec<_>>();
    if type_or_alias_for_type_name(module, current_module, current_package, &segments) {
        return None;
    }
    match segments.as_slice() {
        [name] => module.schemas.iter().find(|schema| {
            schema.name.as_deref() == Some(name)
                && schema.module_name.as_deref() == current_module
                && schema.package_name.as_deref() == current_package
        }),
        [_, .., name] => {
            let use_decl = normal_imported_use_for_path_in_owner(
                module,
                &segments[..segments.len() - 1],
                current_module,
                current_package,
            )?;
            let target = use_decl.resolved_target();
            module.schemas.iter().find(|schema| {
                schema.name.as_deref() == Some(name)
                    && schema.module_name.as_deref() == Some(target.module.as_str())
                    && schema.package_name == target.package
            })
        }
        _ => None,
    }
}

fn type_or_alias_for_type_name(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    segments: &[String],
) -> bool {
    match segments {
        [name] => type_or_alias_in_module(module, current_module, current_package, name, true),
        [_, .., name] => normal_imported_use_for_path_in_owner(
            module,
            &segments[..segments.len() - 1],
            current_module,
            current_package,
        )
        .is_some_and(|use_decl| {
            let target = use_decl.resolved_target();
            type_or_alias_in_module(
                module,
                Some(&target.module),
                target.package.as_deref(),
                name,
                false,
            )
        }),
        _ => false,
    }
}

fn type_or_alias_in_module(
    module: &SurfaceModule,
    module_name: Option<&str>,
    package_name: Option<&str>,
    name: &str,
    local: bool,
) -> bool {
    module.types.iter().any(|ty| {
        ty.name.as_deref() == Some(name)
            && ty.module_name.as_deref() == module_name
            && ty.package_name.as_deref() == package_name
            && (local || ty.visibility == Visibility::Public)
    }) || module.aliases.iter().any(|alias| {
        alias.kind == PublicAliasKind::Type
            && alias.name.as_deref() == Some(name)
            && alias.module_name.as_deref() == module_name
            && alias.package_name.as_deref() == package_name
            && !public_alias_has_invalid_target_leaf(module, alias, Some(NameClass::Type))
    })
}

pub(super) fn schema_type_reference_diagnostic(
    schema: &SchemaDecl,
    node_id: String,
    span: SourceSpan,
    use_kind: &'static str,
) -> Diagnostic {
    let schema_name = schema.name.as_deref().unwrap_or("<missing>");
    Diagnostic::new(
        "type.schema_reference",
        Severity::Error,
        DiagnosticKind::Type,
        format!("schema `{schema_name}` cannot be used as an ordinary type"),
        Some(span),
        JsonValue::object([
            ("phase", JsonValue::string("type")),
            ("node_id", JsonValue::string(node_id)),
            ("schema", JsonValue::string(schema_name)),
            ("use_kind", JsonValue::string(use_kind)),
        ]),
    )
}

pub(in crate::analysis) fn exact_width_binary_primitive_name(name: &str) -> Option<&'static str> {
    EXACT_WIDTH_BINARY_PRIMITIVES
        .iter()
        .copied()
        .find(|primitive| *primitive == name)
}

const EXACT_WIDTH_BINARY_PRIMITIVES: &[&str] = &[
    "UInt1", "UInt2", "UInt3", "UInt4", "UInt5", "UInt6", "UInt7", "UInt8", "UInt16be", "UInt16le",
    "UInt24be", "UInt24le", "UInt31be", "UInt31le", "UInt32be", "UInt32le", "UInt40be", "UInt40le",
    "UInt48be", "UInt48le", "UInt56be", "UInt56le", "UInt64be", "UInt64le",
];

pub(in crate::analysis) fn exact_width_schema_primitive_diagnostic(
    primitive: &str,
    schema: Option<&SchemaDecl>,
    field: Option<&SchemaField>,
    node_id: String,
    span: SourceSpan,
    reason: &'static str,
) -> Diagnostic {
    let details = schema_primitive_details(primitive, schema, field, node_id, reason);
    Diagnostic::new(
        "schema.exact_width_primitive",
        Severity::Error,
        DiagnosticKind::Type,
        format!(
            "binary schema primitive `{primitive}` can only be used in a `format binary` schema field"
        ),
        Some(span),
        JsonValue::object(details),
    )
}

fn schema_primitive_details(
    primitive: &str,
    schema: Option<&SchemaDecl>,
    field: Option<&SchemaField>,
    node_id: String,
    reason: &'static str,
) -> Vec<(&'static str, JsonValue)> {
    let mut details = vec![
        ("phase", JsonValue::string("schema")),
        ("node_id", JsonValue::string(node_id)),
        ("primitive", JsonValue::string(primitive.to_string())),
        ("reason", JsonValue::string(reason)),
    ];
    if let Some(schema) = schema {
        details.push((
            "schema",
            JsonValue::string(schema.name.as_deref().unwrap_or("<missing>")),
        ));
    }
    if let Some(field) = field {
        details.push(("field", JsonValue::string(field.name.clone())));
    }
    details
}
