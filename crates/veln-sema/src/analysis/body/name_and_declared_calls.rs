use super::*;
use crate::effect_rows::EffectRowSubstitutions;
use crate::types::ModuleValueLookup;

mod call_argument_checks;
mod diagnostics;
mod generic;
mod generic_inference;
mod generic_values;
mod io_provider_state;
mod local_context;

pub(super) use generic_inference::PendingGenericCall;

use call_argument_checks::call_argument_expected;
use diagnostics::{ambiguous_module_value_candidate, module_value_not_callable_diagnostic};
use io_provider_state::{
    call_arity_is_valid, inferred_io_provider_arguments, io_provider_argument_evidence,
};

type InferredCallArgument<'a> = (&'a Expr, ExpectedType, Type, bool);

impl<'a> FunctionChecker<'a> {
    pub(super) fn infer_name_path(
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
        match self.environment.module_value_path_in_owner(
            segments,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            ModuleValueLookup::Available(value) => {
                let ty = value.ty.clone();
                if segments.len() > 1
                    && self.active_stable_place_refinements()
                    && let Some(refinement) =
                        self.qualified_module_value_stable_refinement(segments)
                {
                    return transparent_alias_presented_type(&ty, refinement);
                }
                return ty;
            }
            ModuleValueLookup::Unavailable => return Type::Unknown,
            ModuleValueLookup::Ambiguous => {
                return self.ambiguous_module_value(segments, expr);
            }
            ModuleValueLookup::Missing => {}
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
        let matching_expected = expected
            .filter(|expected| adt::type_matches_descriptor(&expected.ty, constructor.descriptor));
        let inferred_args = matching_expected
            .and_then(|expected| {
                unification::adt_args(&expected.ty, constructor.descriptor).map(<[Type]>::to_vec)
            })
            .unwrap_or_else(|| vec![Type::Unknown; constructor.descriptor.type_parameters.len()]);
        let inferred = adt::refined_constructed_type_from_args(constructor, &inferred_args);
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
        inferred
    }

    fn infer_non_constructor_name(
        &mut self,
        segments: &[String],
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        match segments {
            [name] => self.infer_bare_name(name, expr, expected),
            _ => self.infer_qualified_function_value(segments, expr, expected),
        }
    }

    fn infer_bare_name(
        &mut self,
        name: &str,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        debug_assert!(self.visible_binding_index(name).is_none());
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

    fn ambiguous_module_value(&mut self, segments: &[String], expr: &Expr) -> Type {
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

    pub(super) fn infer_local_binding_name(
        &mut self,
        name: &str,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        let index = self.visible_binding_index(name)?;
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
        let current = self.binding_type(index);
        if let Some(dictionary) = crate::types::empty_record_dictionary_context(
            &current,
            expected.map(|expected| &expected.ty),
        ) {
            self.set_binding_type(index, dictionary.clone());
            return Some(dictionary.clone());
        }
        if current.contains_unknown()
            && let Some(expected) = expected
            && !expected.ty.contains_unknown()
        {
            let mut constrained = current;
            adt::merge_type_holes(&mut constrained, &expected.ty);
            self.set_binding_type(index, constrained.clone());
            return Some(constrained);
        }
        Some(current)
    }

    pub(super) fn infer_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Type {
        if let Some(ty) = self.infer_local_callable_call(expr, callee, args) {
            return ty;
        }
        if let Some(ty) = self.infer_module_value_call(callee, args) {
            return ty;
        }
        if let Some(ty) = self.infer_constructor_call(expr, callee, args, expected) {
            return ty;
        }
        if let Some(ty) = self.infer_explicit_generic_call(expr, callee, args, expected) {
            return ty;
        }
        if let Some(ty) = self.infer_implicit_generic_call(expr, callee, args, expected) {
            return ty;
        }
        if let Some(ty) = self.infer_declared_call(expr, callee, args, expected) {
            return ty;
        }
        if let Some(ty) = self.infer_prelude_call(callee, args, expected) {
            return ty;
        }
        if let Some(ty) = self.diagnose_method_call(expr, callee, args) {
            return ty;
        }
        self.infer_unresolved_call(callee, args)
    }

    fn infer_module_value_call(&mut self, callee: &Expr, args: &[Expr]) -> Option<Type> {
        let segments = callee.callee_name_path()?;
        if matches!(segments, [name] if self.visible_binding_index(name).is_some()) {
            return None;
        }
        match self.environment.module_value_path_in_owner(
            segments,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            ModuleValueLookup::Available(value) => {
                self.diagnostics
                    .push(module_value_not_callable_diagnostic(value, callee));
            }
            ModuleValueLookup::Unavailable => {}
            ModuleValueLookup::Ambiguous => {
                self.ambiguous_module_value(segments, callee);
            }
            ModuleValueLookup::Missing => return None,
        }
        self.infer_unconstrained_arguments(args);
        Some(Type::Unknown)
    }

    pub(super) fn infer_local_callable_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
    ) -> Option<Type> {
        let ExprKind::NamePath { segments, .. } = &callee.kind else {
            return None;
        };
        let [name] = segments.as_slice() else {
            return None;
        };
        let binding_index = self.visible_binding_index(name)?;
        self.record_defer_capture(binding_index, name, callee.span.start.offset);
        let binding = &self.bindings[binding_index];
        if binding.generic_scheme.is_some() {
            return None;
        }
        let type_origin = binding.type_origin.clone();
        let call_bound_effect_row = binding.call_bound_effect_row.clone();
        let Type::Function {
            params,
            variadic,
            return_type,
            effects,
        } = self.binding_type(binding_index)
        else {
            return None;
        };
        let origin = CallOrigin {
            node_id: callee.node_id,
            span: callee.span.clone(),
            declaration_span: None,
            symbol: name.clone(),
            effects,
            schema_encode: binding.schema_encode_callable,
        };
        let instantiated_effects = self.check_call_arguments_with_origin(
            args,
            &params,
            variadic.as_deref(),
            &origin,
            type_origin.as_ref(),
            call_bound_effect_row.as_deref(),
        );
        if let Some(instantiated_effects) = instantiated_effects {
            self.record_call_effects(expr, &origin, &instantiated_effects);
            return Some(self.instantiate_checked_row_call(
                callee,
                &params,
                variadic.as_deref(),
                &return_type,
                &instantiated_effects,
            ));
        }
        Some(if call_bound_effect_row.is_some() {
            Type::Unknown
        } else {
            *return_type
        })
    }

    pub(super) fn infer_constructor_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        if let ExprKind::NamePath { segments, .. } = &callee.kind {
            if segments.len() == 1
                && let Some(ty) =
                    self.infer_expected_payload_constructor_call(expr, args, expected, segments)
            {
                return Some(ty);
            }
            match self.environment.adts.constructor(
                segments,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
            ) {
                ConstructorLookup::Found(constructor)
                    if !constructor.variant.payload_fields.is_empty() =>
                {
                    return Some(self.infer_adt_constructor(expr, args, expected, constructor));
                }
                ConstructorLookup::Found(_) => {}
                ConstructorLookup::Ambiguous => {
                    if let Some(ty) =
                        self.infer_expected_payload_constructor_call(expr, args, expected, segments)
                    {
                        return Some(ty);
                    }
                    self.push_ambiguous_name(
                        callee.node_id,
                        callee.span.clone(),
                        &segments.join("::"),
                        "call_target",
                    );
                    return Some(Type::Unknown);
                }
                ConstructorLookup::Missing => {
                    return self.infer_quarantined_constructor_call(expr, args, expected, segments);
                }
            }
        }
        None
    }

    fn infer_expected_payload_constructor_call(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        segments: &[String],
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
            .filter(|constructor| !constructor.variant.payload_fields.is_empty())?;
        Some(self.infer_adt_constructor(expr, args, expected, constructor))
    }

    fn infer_quarantined_constructor_call(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        segments: &[String],
    ) -> Option<Type> {
        let constructor = self
            .environment
            .quarantined_explicit_import_constructor_in_owner(
                segments,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            )?;
        if args.len() != constructor.variant.payload_fields.len() {
            self.diagnostics
                .push(quarantined_constructor_arity_diagnostic(
                    expr,
                    constructor,
                    args.len(),
                ));
        }
        Some(self.infer_adt_constructor(expr, args, expected, constructor))
    }

    pub(super) fn infer_declared_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        if self.bare_call_is_ambiguous(callee) {
            self.infer_ambiguous_declared_call(callee, args);
            return Some(Type::Unknown);
        }
        if self.declared_call_is_standard_prelude(callee) {
            return None;
        }
        if crate::call_resolution::io_provider_state_operation(
            callee,
            crate::call_resolution::CallResolutionContext {
                environment: self.environment,
                current_module: self.function.module_name.as_deref(),
                current_package: self.function.package_name.as_deref(),
            },
        )
        .is_some()
        {
            return self.infer_io_provider_state_call(expr, callee, args, expected);
        }

        self.infer_ordinary_declared_call(expr, callee, args, expected)
    }

    fn infer_ordinary_declared_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        let first_type = args.first().and_then(|arg| self.shallow_expr_type(arg));
        let second_type = args.get(1).and_then(|arg| self.shallow_expr_type(arg));
        let (params, variadic, return_type, origin) = self.call_signature(
            callee,
            expected.map(|expected| &expected.ty),
            crate::call_resolution::CallArgumentEvidence {
                first: first_type.as_ref(),
                second: second_type.as_ref(),
                third: None,
            },
        )?;

        // Compiler-known typed calls can retain a concrete recovery signature
        // even when name validation already rejected a written type argument.
        // Carry that refusal into enclosing calls without suppressing their
        // independently required host evaluation effects.
        let annotations_accepted = !matches!(callee.kind, ExprKind::TypeApply { .. })
            || crate::call_resolution::generic::explicit_arguments(
                callee,
                self.function,
                self.environment,
            )
            .is_some();
        if !annotations_accepted {
            self.rejected_call_applications += 1;
            self.begin_binding_inference_transaction();
        }
        let call_bound_row =
            call_bound_effect_row(&params, variadic.as_ref(), &return_type, &origin.effects);
        if let Some(instantiated_effects) = self.check_call_arguments_with_origin(
            args,
            &params,
            variadic.as_ref(),
            &origin,
            None,
            call_bound_row.as_deref(),
        ) {
            self.record_call_effects(expr, &origin, &instantiated_effects);
            if !annotations_accepted {
                self.rollback_binding_inference_transaction();
                return Some(return_type);
            }
            return Some(self.instantiate_checked_row_call(
                callee,
                &params,
                variadic.as_ref(),
                &return_type,
                &instantiated_effects,
            ));
        }
        if !annotations_accepted {
            self.rollback_binding_inference_transaction();
        }
        Some(if call_bound_row.is_some() {
            Type::Unknown
        } else {
            return_type
        })
    }

    fn infer_ambiguous_declared_call(&mut self, callee: &Expr, args: &[Expr]) {
        if let ExprKind::NamePath { segments, .. } = &callee.kind
            && let [name] = segments.as_slice()
        {
            self.push_ambiguous_unqualified_function_import(
                callee.node_id,
                callee.span.clone(),
                name,
                "call_target",
            );
        }
        self.infer_unconstrained_arguments(args);
    }

    fn infer_io_provider_state_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        let operation = self.io_provider_state_operation(callee)?;
        let mut actuals = self.infer_io_provider_state_actuals(&operation, args, expected);
        let (params, variadic, return_type, origin) = self.call_signature(
            callee,
            expected.map(|expected| &expected.ty),
            io_provider_argument_evidence(&actuals),
        )?;
        self.reinfer_io_provider_state_cell(&operation, args, &params, &origin, &mut actuals);
        let valid_arity = call_arity_is_valid(args.len(), params.len(), variadic.as_ref());
        let call_bound_row =
            call_bound_effect_row(&params, variadic.as_ref(), &return_type, &origin.effects);
        let inferred =
            inferred_io_provider_arguments(args, &actuals, &params, variadic.as_ref(), &origin);
        let row_substitutions = solve_call_bound_effect_row(
            call_bound_row.as_deref(),
            inferred
                .iter()
                .map(|(_, expected, actual, _)| (&expected.ty, actual)),
        );
        let valid_arguments =
            self.check_inferred_call_arguments(&inferred, &origin, &row_substitutions);
        if valid_arity && valid_arguments {
            self.record_call_effects(expr, &origin, &row_substitutions);
            let return_type = instantiate_effect_rows_in_type(&return_type, &row_substitutions);
            if operation == "state" {
                self.checked_call_types
                    .state
                    .insert(expr.node_id, return_type.clone());
            }
            return Some(return_type);
        }
        Some(if call_bound_row.is_some() {
            Type::Unknown
        } else {
            return_type
        })
    }

    pub(super) fn declared_call_is_standard_prelude(&self, callee: &Expr) -> bool {
        if self.function.module_name.as_deref() == Some("std::prelude") {
            return false;
        }
        let ExprKind::NamePath { segments, .. } = &callee.kind else {
            return false;
        };
        let function = match segments.as_slice() {
            [name] => self
                .environment
                .unqualified_function_in_owner(
                    name,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                )
                .found(),
            _ => self.environment.function_path_in_owner(
                segments,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            ),
        };
        function.is_some_and(|function| {
            function.module_name.as_deref() == Some("std::prelude")
                && crate::prelude::prelude_signature(&function.name, None).is_some()
        })
    }
}
