use super::diagnostics::ambiguous_module_value_candidate;
use super::*;

impl FunctionChecker<'_> {
    pub(in crate::analysis::body) fn infer_name_path(
        &mut self,
        segments: &[String],
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        if let [name] = segments
            && let Some(ty) = self.infer_local_binding_name(name, expr, expected)
        {
            return ty;
        }
        if let Some(ty) = self.infer_module_value_name(segments, expr) {
            return ty;
        }
        if segments.len() == 1
            && let Some(ty) = self.infer_expected_nullary_constructor(segments, expr, expected)
        {
            return ty;
        }
        match self.environment.adts.nullary_constructor(
            segments,
            self.function.module_name.as_deref(),
            &self.resolution_uses,
        ) {
            ConstructorLookup::Found(constructor) => {
                self.infer_nullary_constructor_name(segments, expr, expected, constructor)
            }
            ConstructorLookup::Ambiguous => {
                if let Some(ty) = self.infer_expected_nullary_constructor(segments, expr, expected)
                {
                    return ty;
                }
                self.push_ambiguous_name(
                    expr.node_id,
                    expr.span.clone(),
                    &segments.join("::"),
                    "value",
                );
                Type::Unknown
            }
            ConstructorLookup::Missing => self.infer_non_constructor_name(segments, expr, expected),
        }
    }

    fn infer_module_value_name(&mut self, segments: &[String], expr: &Expr) -> Option<Type> {
        match self.environment.module_value_path_in_owner(
            segments,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            ModuleValueLookup::Available(value) => {
                let ty = value.ty().as_type().clone();
                if segments.len() > 1
                    && self.active_stable_place_refinements()
                    && let Some(refinement) =
                        self.qualified_module_value_stable_refinement(segments)
                {
                    return Some(transparent_alias_presented_type(&ty, refinement));
                }
                #[cfg(feature = "typing-oracle")]
                if let Some(body) = self.observations.as_mut() {
                    body.read_module_value(expr.node_id, value);
                }
                Some(ty)
            }
            ModuleValueLookup::Recovery(value) => {
                let ty = value.recovery_type().clone();
                self.record_int_type_evidence(expr.node_id, &ty, false);
                Some(ty)
            }
            ModuleValueLookup::Unavailable => Some(Type::Unknown),
            ModuleValueLookup::Ambiguous => Some(self.ambiguous_module_value(segments, expr)),
            ModuleValueLookup::Missing => None,
        }
    }

    fn infer_expected_nullary_constructor(
        &mut self,
        segments: &[String],
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        let constructor = expected
            .and_then(|expected| {
                self.environment.adts.descriptor_for_type_prefer_module(
                    &expected.ty,
                    self.function.module_name.as_deref(),
                )
            })
            .and_then(|descriptor| {
                self.environment.adts.constructor_for_descriptor(
                    segments,
                    descriptor,
                    self.function.module_name.as_deref(),
                    &self.resolution_uses,
                )
            })
            .filter(|constructor| constructor.variant.payload_fields.is_empty())?;
        Some(self.infer_nullary_constructor_name(segments, expr, expected, constructor))
    }

    fn infer_nullary_constructor_name(
        &mut self,
        segments: &[String],
        expr: &Expr,
        expected: Option<&ExpectedType>,
        constructor: AdtConstructor<'_>,
    ) -> Type {
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = self.observations.as_mut() {
            body.constructor(expr.node_id, constructor, &self.environment.adts, false);
        }
        let diagnostics_before = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        let matching_expected = expected
            .filter(|expected| adt::type_matches_descriptor(&expected.ty, constructor.descriptor));
        let inferred_args = matching_expected
            .and_then(|expected| {
                unification::adt_args(&expected.ty, constructor.descriptor).map(<[Type]>::to_vec)
            })
            .unwrap_or_else(|| vec![Type::Unknown; constructor.descriptor.type_parameters.len()]);
        let inferred = adt::refined_constructed_type_from_args(constructor, &inferred_args);
        self.divisor_admission
            .operand_types
            .record_constructed_type(expr.node_id, &inferred, &[]);
        if inferred.contains_unknown() {
            let inferred_base = adt::constructed_type_from_args(constructor, &inferred_args);
            if adt::nullary_constructor_needs_context(&inferred, expected.is_some(), constructor) {
                self.push_ambiguous_constructor_type(
                    expr.node_id,
                    expr.span.clone(),
                    &segments.join("::"),
                    &inferred_base,
                );
            }
            return inferred;
        }
        self.retain_expression_type(expr, &inferred, diagnostics_before, rejected_before);
        inferred
    }

    fn infer_non_constructor_name(
        &mut self,
        segments: &[String],
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        match segments {
            [name] => self.infer_nonlocal_bare_name(name, expr, expected),
            _ => self.infer_qualified_function_value(segments, expr, expected),
        }
    }

    fn infer_nonlocal_bare_name(
        &mut self,
        name: &str,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        if self.bare_prelude_import_is_ambiguous(name) {
            return self.ambiguous_function_value(name, expr);
        }
        match self.environment.unqualified_function_in_owner(
            name,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            FunctionLookup::Found(function) => {
                self.infer_declared_function_value(function, expr, expected)
            }
            FunctionLookup::Ambiguous => self.ambiguous_function_value(name, expr),
            FunctionLookup::Missing => self.infer_recovered_bare_name(name, expr),
        }
    }

    fn ambiguous_function_value(&mut self, name: &str, expr: &Expr) -> Type {
        self.push_ambiguous_unqualified_function_import(
            expr.node_id,
            expr.span.clone(),
            name,
            "value",
        );
        Type::Unknown
    }

    pub(super) fn ambiguous_module_value(&mut self, segments: &[String], expr: &Expr) -> Type {
        let symbol = segments.join("::");
        let mut diagnostic = Diagnostic::new(
            "name.ambiguous",
            Severity::Error,
            DiagnosticKind::Name,
            format!("ambiguous value `{symbol}`"),
            Some(expr.span.clone()),
            JsonValue::object([
                ("phase", JsonValue::string("name")),
                ("node_id", JsonValue::string(expr.node_id.display("name"))),
                ("symbol", JsonValue::string(&symbol)),
                ("namespace", JsonValue::string("value")),
                ("resolution_status", JsonValue::string("ambiguous")),
            ]),
        );
        for candidate in self.environment.module_value_ambiguity_candidates(
            segments,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            diagnostic
                .related
                .push(ambiguous_module_value_candidate(&symbol, &candidate));
        }
        self.diagnostics.push(diagnostic);
        Type::Unknown
    }

    fn infer_recovered_bare_name(&mut self, name: &str, expr: &Expr) -> Type {
        if let Some(function) = self.environment.local_function_value_recovery_in_owner(
            name,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            return function.ty();
        }
        if self
            .environment
            .local_value_recovery_candidate_count_in_owner(
                name,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            )
            + self.invalid_local_binding_recovery_count(name)
            == 1
        {
            return Type::Unknown;
        }
        self.push_unresolved_name(expr.node_id, expr.span.clone(), name, "value");
        Type::Unknown
    }

    fn infer_qualified_function_value(
        &mut self,
        segments: &[String],
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        if let Some(function) = self.environment.function_path_for_value_in_owner(
            segments,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            return self.infer_declared_function_value(function, expr, expected);
        }
        if self
            .environment
            .quarantined_import_value_recovery_candidate_count(
                segments,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            )
            == 1
        {
            return Type::Unknown;
        }
        let symbol = segments.join("::");
        self.push_unresolved_name(expr.node_id, expr.span.clone(), &symbol, "value");
        Type::Unknown
    }

    pub(in crate::analysis::body) fn infer_local_binding_name(
        &mut self,
        name: &str,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        let index = self.visible_binding_index(name)?;
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = &mut self.observations
            && let Some(declaration) = self.bindings[index]
                .handler_parameter
                .as_ref()
                .or_else(|| self.local_names.get(name).map(|(key, _)| key))
        {
            body.local_references
                .insert(expr.node_id, declaration.clone());
        }
        self.record_defer_capture(index, name, expr.span.start.offset);
        if let Some(group) = self.bindings[index].transparent_alias_group
            && self.transparent_alias_groups[group]
                .pending_generic_call
                .is_some()
        {
            return Some(self.complete_pending_generic_local(index, group, expr, expected));
        }
        if let Some(function) = self.bindings[index].generic_scheme.clone() {
            return Some(self.infer_declared_function_value(&function, expr, expected));
        }
        Some(self.infer_monomorphic_local_binding(index, expr, expected))
    }

    fn infer_monomorphic_local_binding(
        &mut self,
        index: usize,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        let current = self.binding_type(index);
        if let Some(dictionary) = crate::types::empty_record_dictionary_context(
            &current,
            expected.map(|expected| &expected.ty),
        ) {
            self.set_binding_type(index, dictionary.clone());
            self.divisor_admission
                .operand_types
                .record_constructed_type(expr.node_id, dictionary, &[]);
            return dictionary.clone();
        }
        self.divisor_admission
            .operand_types
            .forward_binding(expr.node_id, &self.bindings[index]);
        if current.contains_unknown()
            && let Some(expected) = expected
            && !expected.ty.contains_unknown()
        {
            let mut constrained = current;
            adt::merge_type_holes(&mut constrained, &expected.ty);
            self.set_binding_type(index, constrained.clone());
            return constrained;
        }
        current
    }
}
