use super::*;

impl TypeEnvironment {
    pub(crate) fn invalid_cased_path_segment<'a>(
        &'a self,
        segments: &[String],
        segment_spans: &[SourceSpan],
        enclosing_function_span: &SourceSpan,
    ) -> Option<&'a InvalidName> {
        self.invalid_names.iter().find(|invalid| {
            invalid.occurrence == NameOccurrence::PathSegment
                && invalid
                    .enclosing_function_span
                    .as_ref()
                    .is_some_and(|span| {
                        span.file == enclosing_function_span.file
                            && span.start.offset == enclosing_function_span.start.offset
                            && span.end.offset == enclosing_function_span.end.offset
                    })
                && invalid
                    .segment_index
                    .is_some_and(|index| index < segments.len() && index < segment_spans.len())
                && invalid.segment_index.is_some_and(|index| {
                    invalid.name == segments[index]
                        && invalid.span.file == segment_spans[index].file
                        && invalid.span.start.offset == segment_spans[index].start.offset
                        && invalid.span.end.offset == segment_spans[index].end.offset
                })
        })
    }

    pub(super) fn functions_named(&self, name: &str) -> impl Iterator<Item = &FunctionSignature> {
        self.functions_by_name
            .get(name)
            .into_iter()
            .flatten()
            .map(|index| &self.functions[*index])
    }

    pub(crate) fn for_module_value_navigation(module: &SurfaceModule) -> Self {
        facts::for_module_value_navigation(module)
    }

    pub(crate) fn from_module(module: &SurfaceModule) -> Self {
        Self::from_module_with_base(module, None)
    }

    // Path roles depend on declaration identity, visibility, and arity, not inferred
    // parameter/return types or effects. Do not use this environment for typechecking.
    pub(crate) fn for_path_classification(module: &SurfaceModule) -> Self {
        facts::from_module_for_path_classification(module)
    }

    #[cfg(test)]
    pub(crate) fn from_module_with_base_for_test(
        module: &SurfaceModule,
        base: &TypeEnvironment,
    ) -> Self {
        Self::from_module_with_base(module, Some(base))
    }

    pub(crate) fn from_module_with_standard(
        module: &SurfaceModule,
        standard: &ReusableStandardEnvironment,
    ) -> Self {
        if standard.identity != standard_semantic_identity() {
            return Self::from_module(module);
        }
        let application_module = module_without_reusable_standard_declarations(module, standard);
        let standard_module_names = reusable_standard_module_names_for(module);
        let standard_environment = standard.environment_for_modules(&standard_module_names);
        if application_module_is_empty(&application_module) {
            return standard_environment.as_ref().clone();
        }
        #[cfg(test)]
        standard_reuse_counters::record_application_prepare();
        Self::from_module_with_base(&application_module, Some(standard_environment.as_ref()))
    }

    pub(crate) fn from_application_module_with_standard(
        application_module: &SurfaceModule,
        selected_standard_module: &SurfaceModule,
        standard: &ReusableStandardEnvironment,
    ) -> Self {
        let standard_module_names = module_standard_names(selected_standard_module);
        Self::from_application_module_with_standard_module_names(
            application_module,
            &standard_module_names,
            standard,
        )
    }

    pub(crate) fn from_application_module_with_standard_module_names(
        application_module: &SurfaceModule,
        standard_module_names: &BTreeSet<String>,
        standard: &ReusableStandardEnvironment,
    ) -> Self {
        if standard.identity != standard_semantic_identity() {
            return Self::from_module(application_module);
        }
        let application_module =
            module_without_reusable_standard_declarations(application_module, standard);
        let standard_environment = standard.environment_for_modules(standard_module_names);
        if application_module_is_empty(&application_module) {
            return standard_environment.as_ref().clone();
        }
        #[cfg(test)]
        standard_reuse_counters::record_application_prepare();
        Self::from_module_with_base(&application_module, Some(standard_environment.as_ref()))
    }

    #[cfg(test)]
    pub(crate) fn standard_function_modules_for_test(&self) -> BTreeSet<String> {
        self.functions
            .iter()
            .filter_map(|function| function.module_name.clone())
            .filter(|module| is_standard_module_name(Some(module.as_str())))
            .collect()
    }

    pub(super) fn from_module_with_base(
        module: &SurfaceModule,
        base: Option<&TypeEnvironment>,
    ) -> Self {
        facts::from_module_with_base(module, base)
    }

    pub(crate) fn resolved_function_alias_targets<'a>(
        &'a self,
        module: &'a SurfaceModule,
    ) -> impl Iterator<Item = (&'a PublicAlias, &'a FunctionSignature)> {
        super::super::public_aliases::function_alias_targets(module, &self.functions)
    }

    pub(crate) fn function(&self, name: &str) -> Option<&FunctionSignature> {
        self.functions_named(name).next()
    }

    pub(crate) fn function_type_parameter(
        &self,
        identity: &str,
    ) -> Option<(
        &FunctionSignature,
        &crate::types::signatures::FunctionTypeParameter,
    )> {
        #[cfg(test)]
        super::type_parameters::FUNCTION_TYPE_PARAMETER_PROVENANCE_WORK
            .update(|(entries, probes)| (entries, probes + 1));
        let (function_index, parameter_index) =
            *self.function_type_parameters_by_identity.get(identity)?;
        let function = self.functions.get(function_index)?;
        let parameter = function.type_parameters.get(parameter_index)?;
        (parameter.identity == identity).then_some((function, parameter))
    }

    #[cfg(test)]
    pub(crate) fn function_is_published_for_test(&self, name: &str) -> bool {
        self.functions_named(name).any(|function| {
            !self
                .unpublished_functions
                .contains(&function_publication_key(function))
        })
    }

    #[cfg(test)]
    pub(in crate::types) fn exportable_function_declarations(
        &self,
    ) -> impl Iterator<Item = &FunctionSignature> {
        self.functions.iter().filter(|function| {
            !self
                .unpublished_functions
                .contains(&function_publication_key(function))
        })
    }

    pub(in crate::types) fn function_publications(
        &self,
    ) -> impl Iterator<Item = FunctionPublication<'_>> {
        self.functions.publications().filter(|publication| {
            let declaration = match publication {
                FunctionPublication::Accepted(signature) => signature.as_signature(),
                FunctionPublication::Recovery(declaration) => declaration,
            };
            !self
                .unpublished_functions
                .contains(&function_publication_key(declaration))
        })
    }

    pub(crate) fn function_is_published(&self, function: &Function) -> bool {
        !self
            .unpublished_functions
            .contains(&source_function_publication_key(function))
    }

    #[cfg(test)]
    pub(crate) fn local_function_value_recovery(
        &self,
        name: &str,
        current_module: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.local_function_value_recovery_in_owner(name, current_module, None)
    }

    pub(crate) fn local_function_value_recovery_in_owner(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        if self.local_value_recovery_candidate_count_in_owner(name, current_module, current_package)
            != 1
        {
            return None;
        }
        let mut matches = self
            .function_recovery_signatures
            .iter()
            .filter(|signature| {
                signature.module_name.as_deref() == current_module
                    && signature.package_name.as_deref() == current_package
                    && signature.name == name
            });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    pub(crate) fn local_value_recovery_candidate_count_in_owner(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> usize {
        self.local_function_value_recovery_count(name, current_module, current_package)
            + self.local_constructor_recovery_count(name, current_module, current_package, None)
    }

    pub(super) fn local_function_value_recovery_count(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> usize {
        self.function_recovery_signatures
            .iter()
            .filter(|signature| {
                signature.module_name.as_deref() == current_module
                    && signature.package_name.as_deref() == current_package
                    && signature.name == name
            })
            .count()
    }

    #[cfg(test)]
    pub(crate) fn local_call_recovery_candidate_count(
        &self,
        name: &str,
        current_module: Option<&str>,
        arg_count: usize,
    ) -> usize {
        self.local_call_recovery_candidate_count_in_owner(name, current_module, None, arg_count)
    }

    pub(crate) fn local_call_recovery_candidate_count_in_owner(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
        arg_count: usize,
    ) -> usize {
        self.local_function_call_recovery_count(name, current_module, current_package, arg_count)
            + self.local_constructor_recovery_count(
                name,
                current_module,
                current_package,
                Some(arg_count),
            )
    }

    pub(super) fn local_function_call_recovery_count(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
        arg_count: usize,
    ) -> usize {
        self.function_recoveries
            .iter()
            .filter(|(key, _)| {
                key.module_name.as_deref() == current_module
                    && key.package_name.as_deref() == current_package
                    && key.name.as_str() == name
                    && key.accepts_arg_count(arg_count)
            })
            .map(|(_, count)| *count)
            .sum::<usize>()
    }

    pub(super) fn local_constructor_recovery_count(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
        arg_count: Option<usize>,
    ) -> usize {
        self.constructor_recoveries
            .iter()
            .filter(|(key, _)| {
                key.module_name.as_deref() == current_module
                    && key.package_name.as_deref() == current_package
                    && key.name.as_str() == name
                    && arg_count.is_none_or(|count| key.field_count == count)
            })
            .map(|(_, count)| *count)
            .sum::<usize>()
    }

    pub(crate) fn function_for(&self, source: &Function) -> Option<&FunctionSignature> {
        let name = source.name.as_deref()?;
        self.functions_named(name).find(|function| {
            function.node_id == source.node_id
                && function.name == name
                && function.module_name == source.module_name
                && function.package_name == source.package_name
                && function.span == source.span
        })
    }

    #[cfg(test)]
    pub(crate) fn unqualified_function(
        &self,
        name: &str,
        current_module: Option<&str>,
    ) -> FunctionLookup<'_> {
        self.unqualified_function_in_owner(name, current_module, None)
    }

    pub(crate) fn unqualified_function_in_owner(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> FunctionLookup<'_> {
        if let Some(function) = self.functions_named(name).find(|function| {
            function.name == name
                && function.module_name.as_deref() == current_module
                && function.package_name.as_deref() == current_package
        }) {
            return FunctionLookup::Found(function);
        }

        let mut matches = self.functions_named(name).filter(|function| {
            self.function_is_unqualified_import(function, name, current_module, current_package)
        });
        let Some(first) = matches.next() else {
            return FunctionLookup::Missing;
        };
        if matches.next().is_some() {
            FunctionLookup::Ambiguous
        } else {
            FunctionLookup::Found(first)
        }
    }

    pub(crate) fn unqualified_function_import_candidates(
        &self,
        name: &str,
        current_module: Option<&str>,
    ) -> Vec<&FunctionSignature> {
        self.functions_named(name)
            .filter(|function| {
                self.function_is_unqualified_import(function, name, current_module, None)
            })
            .collect()
    }

    pub(super) fn function_is_unqualified_import(
        &self,
        function: &FunctionSignature,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> bool {
        function.name == name
            && function.visibility == Visibility::Public
            && function.module_name.as_deref().is_some_and(|module_name| {
                self.uses.iter().any(|use_decl| {
                    crate::name_recovery::use_decl_contributes_bare_exports(use_decl)
                        && use_decl.module_name.as_deref() == current_module
                        && current_package.is_none_or(|package| {
                            use_decl.importing_package.as_deref() == Some(package)
                        })
                        && use_decl.name.as_str() == module_name
                        && function.package_name == use_decl.resolved_target().package
                })
            })
    }

    pub(crate) fn function_path(
        &self,
        segments: &[String],
        current_module: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.function_path_with_inferred_owner(segments, current_module, true)
    }

    pub(crate) fn function_path_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.function_path_with_companion_access(segments, current_module, current_package, true)
    }

    pub(crate) fn function_path_for_value(
        &self,
        segments: &[String],
        current_module: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.function_path_with_inferred_owner(segments, current_module, false)
    }

    pub(crate) fn function_path_for_value_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.function_path_with_companion_access(segments, current_module, current_package, false)
    }

    pub(super) fn function_path_with_inferred_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        allow_companion_private_access: bool,
    ) -> Option<&FunctionSignature> {
        match segments {
            [name] => self.function(name),
            [_, .., name] => {
                let use_decl = imported_use_for_path(
                    &self.uses,
                    &segments[..segments.len() - 1],
                    current_module,
                )?;
                let module_name = use_decl.name.as_str();
                self.functions_named(name).find(|function| {
                    function.module_name.as_deref() == Some(module_name)
                        && imported_function_is_visible(
                            function,
                            use_decl,
                            current_module,
                            allow_companion_private_access
                                .then_some(&self.companion_function_access_targets),
                        )
                })
            }
            _ => None,
        }
    }

    pub(super) fn function_path_with_companion_access(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
        allow_companion_private_access: bool,
    ) -> Option<&FunctionSignature> {
        match segments {
            [name] => self
                .unqualified_function_in_owner(name, current_module, current_package)
                .found(),
            [_, .., name] => {
                let use_decl = imported_use_for_path_in_owner(
                    &self.uses,
                    &segments[..segments.len() - 1],
                    current_module,
                    current_package,
                )?;
                let module_name = use_decl.name.as_str();
                self.functions_named(name).find(|function| {
                    function.module_name.as_deref() == Some(module_name)
                        && imported_function_is_visible(
                            function,
                            use_decl,
                            current_module,
                            allow_companion_private_access
                                .then_some(&self.companion_function_access_targets),
                        )
                })
            }
            _ => None,
        }
    }
}
