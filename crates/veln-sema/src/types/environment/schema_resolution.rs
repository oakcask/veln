use super::*;

impl TypeEnvironment {
    #[cfg(test)]
    pub(crate) fn schema_decode_step_signature(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.schema_decode_step_signature_in_owner(schema_path, current_module, None)
    }

    pub(crate) fn schema_decode_step_signature_in_owner(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.schema_helper_signature(
            schema_path,
            current_module,
            current_package,
            schema_decode_step_function_name,
        )
    }

    pub(crate) fn schema_encode_signature_in_owner(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.schema_helper_signature(
            schema_path,
            current_module,
            current_package,
            schema_encode_function_name,
        )
    }

    pub(crate) fn schema_runtime_validation_signature_in_owner(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.schema_helper_signature(
            schema_path,
            current_module,
            current_package,
            schema_runtime_validation_function_name,
        )
    }

    pub(super) fn schema_helper_signature(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
        helper_name_for: fn(&str) -> String,
    ) -> Option<&FunctionSignature> {
        let schema = self.schema_symbols.schema_target_path(
            schema_path,
            current_module,
            current_package,
            &self.uses,
            true,
            &self.companion_schema_access_targets,
            &mut Vec::new(),
        )?;
        let helper_name = helper_name_for(&schema.name);
        self.functions_named(&helper_name).find(|function| {
            function.module_name == schema.module_name
                && function.package_name == schema.package_name
                && self.schema_helper_is_visible(
                    function.visibility,
                    schema.module_name.as_deref(),
                    current_module,
                )
        })
    }

    pub(crate) fn unsupported_schema_encode_field(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<UnsupportedSchemaEncodeField> {
        let schema = self.schema_symbols.schema_target_path(
            schema_path,
            current_module,
            current_package,
            &self.uses,
            true,
            &self.companion_schema_access_targets,
            &mut Vec::new(),
        )?;
        let field = schema.unsupported_format_neutral_encode_field.clone()?;
        Some(UnsupportedSchemaEncodeField {
            schema_name: schema.name.clone(),
            schema_span: schema.span.clone(),
            field,
        })
    }

    #[cfg(test)]
    pub(crate) fn schema_reference_error(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
    ) -> SchemaReferenceError {
        self.schema_reference_error_in_owner(schema_path, current_module, None)
    }

    pub(crate) fn schema_reference_error_in_owner(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> SchemaReferenceError {
        if self.schema_symbols.schema_path_is_ambiguous(
            schema_path,
            current_module,
            current_package,
        ) {
            return SchemaReferenceError {
                kind: SchemaReferenceErrorKind::Ambiguous,
                resolved_kind: None,
            };
        }
        let wrong_kind =
            self.wrong_schema_reference_kind(schema_path, current_module, current_package);
        let visible_schema = self
            .schema_symbols
            .schema_target_path(
                schema_path,
                current_module,
                current_package,
                &self.uses,
                true,
                &self.companion_schema_access_targets,
                &mut Vec::new(),
            )
            .is_some();
        if visible_schema {
            return SchemaReferenceError {
                kind: SchemaReferenceErrorKind::Unresolved,
                resolved_kind: None,
            };
        }
        if self.schema_symbols.private_schema(
            schema_path,
            current_module,
            current_package,
            &self.uses,
            &self.companion_schema_access_targets,
        ) {
            return SchemaReferenceError {
                kind: SchemaReferenceErrorKind::Private,
                resolved_kind: Some("schema"),
            };
        }
        if let Some(alias_target) = self.schema_symbols.schema_alias_target(
            schema_path,
            current_module,
            current_package,
            &self.uses,
        ) && let Some(kind) = self.wrong_schema_reference_kind(
            &alias_target.target,
            alias_target.module_name.as_deref(),
            alias_target.package_name.as_deref(),
        ) {
            return SchemaReferenceError {
                kind: SchemaReferenceErrorKind::WrongKind,
                resolved_kind: Some(kind),
            };
        }
        if let Some(kind) = wrong_kind {
            return SchemaReferenceError {
                kind: SchemaReferenceErrorKind::WrongKind,
                resolved_kind: Some(kind),
            };
        }
        SchemaReferenceError {
            kind: SchemaReferenceErrorKind::Unresolved,
            resolved_kind: None,
        }
    }

    pub(crate) fn companion_schema_access_target(
        &self,
        current_module: Option<&str>,
    ) -> Option<&str> {
        let current_module = current_module?;
        self.companion_schema_access_targets
            .get(current_module)
            .map(String::as_str)
    }

    pub(super) fn wrong_schema_reference_kind(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&'static str> {
        let (name, module_name, package_name) =
            self.resolve_symbol_module(schema_path, current_module, current_package)?;
        if self.type_symbols.iter().any(|symbol| {
            symbol.name == name.as_str()
                && symbol.module_name.as_deref() == module_name.as_deref()
                && symbol.package_name == package_name
                && self.symbol_is_visible(symbol, module_name.as_deref(), current_module)
        }) {
            return Some("type");
        }
        if self.functions_named(&name).any(|function| {
            function.module_name.as_deref() == module_name.as_deref()
                && function.package_name == package_name
                && self.symbol_is_visible(function, module_name.as_deref(), current_module)
        }) {
            return Some("function");
        }
        None
    }

    pub(super) fn resolve_symbol_module(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<(String, Option<String>, Option<String>)> {
        match segments {
            [name] => Some((
                name.clone(),
                current_module.map(str::to_string),
                current_package.map(str::to_string),
            )),
            [_, .., name] => {
                let use_decl = imported_use_for_path_in_owner(
                    &self.uses,
                    &segments[..segments.len() - 1],
                    current_module,
                    current_package,
                )?;
                Some((
                    name.clone(),
                    Some(use_decl.name.clone()),
                    use_decl.resolved_target().package,
                ))
            }
            _ => None,
        }
    }

    pub(super) fn symbol_is_visible(
        &self,
        symbol: &impl SymbolVisibility,
        module_name: Option<&str>,
        current_module: Option<&str>,
    ) -> bool {
        module_name == current_module || symbol.visibility() == Visibility::Public
    }

    pub(super) fn schema_helper_is_visible(
        &self,
        visibility: Visibility,
        schema_module: Option<&str>,
        current_module: Option<&str>,
    ) -> bool {
        schema_module == current_module
            || visibility == Visibility::Public
            || current_module.is_some_and(|current_module| {
                schema_module.is_some_and(|schema_module| {
                    self.companion_schema_access_targets
                        .get(current_module)
                        .is_some_and(|allowed_target| allowed_target == schema_module)
                })
            })
    }

    pub(super) fn imported_function_is_visible(
        &self,
        function: &FunctionSignature,
        use_decl: &UseDecl,
        current_module: Option<&str>,
        allow_companion_private_access: bool,
    ) -> bool {
        if function.package_name != use_decl.resolved_target().package {
            return false;
        }
        if function.visibility == Visibility::Public {
            return true;
        }
        if use_decl.package.is_some() {
            return false;
        }
        if use_decl.importing_package.as_deref() == Some(veln_stdlib::PACKAGE_NAME)
            && function
                .module_name
                .as_deref()
                .is_some_and(|module| module.starts_with("std::"))
        {
            return true;
        }
        if !allow_companion_private_access {
            return false;
        }
        current_module.is_some_and(|current_module| {
            function.module_name.as_ref().is_some_and(|target_module| {
                self.companion_function_access_targets
                    .get(current_module)
                    .is_some_and(|allowed_target| allowed_target == target_module)
            })
        })
    }
}
