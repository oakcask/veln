use super::*;

pub(super) struct PrivateExposure<'a> {
    pub(super) written_type: String,
    pub(super) base_span: SourceSpan,
    pub(super) variant_span: SourceSpan,
    pub(super) descriptor: &'a AdtDescriptor,
    pub(super) variant: &'a AdtVariantDescriptor,
    pub(super) declaration_span: Option<SourceSpan>,
    pub(super) private_base: bool,
    pub(super) alternative_identity: RefinementAlternativeIdentity,
    pub(super) alias_declarations: Option<TypeAliasExposurePath<'a>>,
    pub(super) record_path: Option<RecordFieldPathRef>,
    pub(super) structural_span: Option<SourceSpan>,
    pub(super) structural_path: Vec<StructuralExposureSegment>,
}

impl PrivateExposure<'_> {
    pub(super) fn diagnostic(&self, boundary: PublicBoundary<'_>) -> Diagnostic {
        let (signature_span, message, declaration_kind, declaration_message) =
            self.primary_context();
        let (span, message) = if let Some(alias) = boundary.function_alias() {
            (
                alias.span.clone(),
                if self.private_base {
                    format!(
                        "public function alias exposes private type `{}`",
                        self.descriptor.identity()
                    )
                } else {
                    format!(
                        "public function alias exposes private variant `{}::{}`",
                        self.descriptor.identity(),
                        self.variant.name
                    )
                },
            )
        } else {
            (signature_span.clone(), message)
        };
        let mut diagnostic = Diagnostic::new(
            "type.variant_refinement_private",
            Severity::Error,
            DiagnosticKind::Type,
            message,
            Some(span),
            self.details(boundary),
        );
        self.append_related_notes(
            boundary,
            &signature_span,
            declaration_kind,
            declaration_message,
            &mut diagnostic,
        );
        diagnostic
    }

    fn details(&self, boundary: PublicBoundary<'_>) -> JsonValue {
        let record_fields = self
            .record_path
            .as_ref()
            .map(materialize_record_field_path)
            .unwrap_or_default();
        JsonValue::object([
            ("written_type", JsonValue::string(self.written_type.clone())),
            ("base_type", JsonValue::string(self.descriptor.identity())),
            ("variant", JsonValue::string(self.variant.name.clone())),
            ("boundary", JsonValue::string(boundary.name())),
            (
                "exposure_path",
                boundary.exposure_path(&record_fields, &self.structural_path),
            ),
        ])
    }

    fn append_related_notes(
        &self,
        boundary: PublicBoundary<'_>,
        signature_span: &SourceSpan,
        declaration_kind: &str,
        declaration_message: String,
        diagnostic: &mut Diagnostic,
    ) {
        if boundary.function_alias().is_some() {
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("function_alias_signature")),
                (
                    "message",
                    JsonValue::string(boundary.signature_related_message()),
                ),
                ("span", span_json(signature_span)),
            ]));
        }
        if let Some(path) = &self.alias_declarations {
            let aliases = path.declarations().collect::<Vec<_>>();
            for alias in aliases {
                diagnostic.related.push(JsonValue::object([
                    ("kind", JsonValue::string("type_alias_declaration")),
                    (
                        "message",
                        JsonValue::string(format!(
                            "Public type alias `{}` is declared here.",
                            alias.identity
                        )),
                    ),
                    ("span", span_json(&alias.span)),
                ]));
            }
        }
        if let Some(span) = &self.declaration_span {
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string(declaration_kind)),
                ("message", JsonValue::string(declaration_message)),
                ("span", span_json(span)),
            ]));
        }
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string(boundary.related_kind())),
            ("message", JsonValue::string(boundary.related_message())),
            ("span", span_json(boundary.span())),
        ]));
    }

    fn primary_context(&self) -> (SourceSpan, String, &'static str, String) {
        let base_type = self.descriptor.identity();
        if let Some(span) = &self.structural_span {
            let declaration_kind = if self.private_base {
                "private_type_declaration"
            } else {
                "private_variant_declaration"
            };
            let declaration_message = if self.private_base {
                format!("Private type `{base_type}` is declared here.")
            } else {
                format!(
                    "Private variant `{}::{}` is declared here.",
                    base_type, self.variant.name
                )
            };
            return (
                span.clone(),
                if self.private_base {
                    format!("public refinement exposes private type `{base_type}`")
                } else {
                    format!(
                        "public refinement exposes private variant `{}::{}`",
                        base_type, self.variant.name
                    )
                },
                declaration_kind,
                declaration_message,
            );
        }
        if self.alias_declarations.is_some() {
            let declaration_kind = if self.private_base {
                "private_type_declaration"
            } else {
                "private_variant_declaration"
            };
            let declaration_message = if self.private_base {
                format!("Private type `{base_type}` is declared here.")
            } else {
                format!(
                    "Private variant `{}::{}` is declared here.",
                    base_type, self.variant.name
                )
            };
            return (
                self.base_span.clone(),
                if self.private_base {
                    format!("public refinement exposes private type `{base_type}`")
                } else {
                    format!(
                        "public refinement exposes private variant `{}::{}`",
                        base_type, self.variant.name
                    )
                },
                declaration_kind,
                declaration_message,
            );
        }
        if self.private_base {
            (
                self.base_span.clone(),
                format!("public refinement exposes private type `{base_type}`"),
                "private_type_declaration",
                format!("Private type `{base_type}` is declared here."),
            )
        } else {
            (
                self.variant_span.clone(),
                format!(
                    "public refinement exposes private variant `{}::{}`",
                    base_type, self.variant.name
                ),
                "private_variant_declaration",
                format!(
                    "Private variant `{}::{}` is declared here.",
                    base_type, self.variant.name
                ),
            )
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum PublicBoundary<'a> {
    Parameter {
        function: &'a Function,
        param: &'a Param,
        alias: Option<&'a PublicAlias>,
    },
    Result {
        function: &'a Function,
        alias: Option<&'a PublicAlias>,
        span: Option<&'a SourceSpan>,
    },
    ModuleValue {
        declaration: &'a ModuleValueDecl,
    },
    AdtPayload {
        declaration: &'a TypeDecl,
        variant: &'a TypeVariantDecl,
        field: &'a TypeVariantField,
    },
}

impl<'a> PublicBoundary<'a> {
    fn function_alias(self) -> Option<&'a PublicAlias> {
        match self {
            Self::Parameter { alias, .. } | Self::Result { alias, .. } => alias,
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Parameter { .. } => "public_parameter",
            Self::Result { .. } => "public_result",
            Self::ModuleValue { .. } => "public_module_value",
            Self::AdtPayload { .. } => "public_adt_payload",
        }
    }

    fn exposure_path(
        self,
        record_fields: &[String],
        structural_path: &[StructuralExposureSegment],
    ) -> JsonValue {
        let mut segments = vec![self.exposure_root()];
        segments.extend(record_fields.iter().map(|field| {
            JsonValue::object([
                ("kind", JsonValue::string("record_field")),
                ("name", JsonValue::string(field.clone())),
            ])
        }));
        segments.extend(structural_path.iter().map(structural_exposure_segment_json));
        JsonValue::array(segments)
    }

    fn exposure_root(self) -> JsonValue {
        match self {
            Self::Parameter { param, .. } => JsonValue::object([
                ("kind", JsonValue::string("parameter")),
                ("name", JsonValue::string(param.name.clone())),
            ]),
            Self::Result { .. } => JsonValue::object([("kind", JsonValue::string("result"))]),
            Self::ModuleValue { declaration } => JsonValue::object([
                ("kind", JsonValue::string("module_value")),
                (
                    "name",
                    JsonValue::string(declaration.name.clone().unwrap_or_default()),
                ),
            ]),
            Self::AdtPayload {
                declaration,
                variant,
                field,
            } => JsonValue::object([
                ("kind", JsonValue::string("adt_payload")),
                (
                    "type",
                    JsonValue::string(declaration.name.clone().unwrap_or_default()),
                ),
                (
                    "variant",
                    JsonValue::string(variant.name.clone().unwrap_or_default()),
                ),
                ("field", JsonValue::string(field.name.clone())),
            ]),
        }
    }

    fn signature_related_message(self) -> String {
        match self {
            Self::Parameter {
                function, param, ..
            } => format!(
                "Parameter `{}` of target function `{}` contains this refinement.",
                param.name,
                function.name.as_deref().unwrap_or("<invalid>"),
            ),
            Self::Result { function, .. } => format!(
                "Result of target function `{}` contains this refinement.",
                function.name.as_deref().unwrap_or("<invalid>"),
            ),
            _ => unreachable!("only function aliases have target signature notes"),
        }
    }

    fn related_kind(self) -> &'static str {
        if self.function_alias().is_some() {
            return "public_function_alias_boundary";
        }
        match self {
            Self::Parameter { .. } => "public_parameter_boundary",
            Self::Result { .. } => "public_result_boundary",
            Self::ModuleValue { .. } => "public_module_value_boundary",
            Self::AdtPayload { .. } => "public_adt_payload_boundary",
        }
    }

    fn related_message(self) -> String {
        if let Some(alias) = self.function_alias() {
            return format!(
                "Public function alias `{}` exposes the target signature.",
                alias.name.as_deref().unwrap_or("<invalid>")
            );
        }
        match self {
            Self::Parameter {
                function, param, ..
            } => format!(
                "Public parameter `{}` of function `{function_name}` exposes this refinement.",
                param.name,
                function_name = function.name.as_deref().unwrap_or("<invalid>")
            ),
            Self::Result { function, .. } => {
                let function_name = function.name.as_deref().unwrap_or("<invalid>");
                format!("Public result of function `{function_name}` exposes this refinement.")
            }
            Self::ModuleValue { declaration } => format!(
                "Public module value `{}` exposes this refinement.",
                declaration.name.as_deref().unwrap_or("<invalid>")
            ),
            Self::AdtPayload {
                declaration,
                variant,
                field,
            } => format!(
                "Public payload `{}` of variant `{}::{}` exposes this refinement.",
                field.name,
                declaration.name.as_deref().unwrap_or("<invalid>"),
                variant.name.as_deref().unwrap_or("<invalid>")
            ),
        }
    }

    fn span(self) -> &'a SourceSpan {
        if let Some(alias) = self.function_alias() {
            return &alias.span;
        }
        match self {
            Self::Parameter { param, .. } => &param.span,
            Self::Result {
                span: Some(span), ..
            } => span,
            Self::Result { function, .. } => &function.span,
            Self::ModuleValue { declaration } => &declaration.annotation_span,
            Self::AdtPayload { field, .. } => &field.span,
        }
    }
}

fn structural_exposure_segment_json(segment: &StructuralExposureSegment) -> JsonValue {
    match segment {
        StructuralExposureSegment::TypeArgument(index) => JsonValue::object([
            ("kind", JsonValue::string("type_argument")),
            ("index", JsonValue::Number(*index as i64)),
        ]),
        StructuralExposureSegment::FunctionParameter(index) => JsonValue::object([
            ("kind", JsonValue::string("function_parameter")),
            ("index", JsonValue::Number(*index as i64)),
        ]),
        StructuralExposureSegment::FunctionResult => {
            JsonValue::object([("kind", JsonValue::string("function_result"))])
        }
        StructuralExposureSegment::RecordField(field) => JsonValue::object([
            ("kind", JsonValue::string("record_field")),
            ("name", JsonValue::string(field.clone())),
        ]),
        StructuralExposureSegment::UnionAlternative(index) => JsonValue::object([
            ("kind", JsonValue::string("union_alternative")),
            ("index", JsonValue::Number(*index as i64)),
        ]),
    }
}
