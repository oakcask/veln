use super::*;
use crate::diagnostics::constructor_arity_mismatch;
use crate::semantic_model::TypeArgs;
use crate::types::ModuleValueLookup;

mod call_argument_checks;
mod diagnostics;
mod generic;
mod generic_inference;
mod generic_values;
mod io_provider_state;
mod local_context;
mod name_values;

pub(super) use generic_inference::PendingGenericCall;

use call_argument_checks::call_argument_expected;
use diagnostics::module_value_not_callable_diagnostic;
use io_provider_state::{
    call_arity_is_valid, inferred_io_provider_arguments, io_provider_argument_evidence,
};

type InferredCallArgument<'a> = (&'a Expr, ExpectedType, Type, bool);

struct OrdinaryDeclaredCall {
    params: TypeArgs,
    variadic: Option<Type>,
    return_type: Type,
    origin: CallOrigin,
    contextual_receiver_conflict: bool,
}

impl<'a> FunctionChecker<'a> {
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
                self.diagnostics.push(module_value_not_callable_diagnostic(
                    value.as_signature(),
                    callee,
                ));
            }
            ModuleValueLookup::Recovery(value) => {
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
        let binding_type = self.binding_type(binding_index);
        if binding_type == Type::Unknown
            && self
                .divisor_admission
                .operand_types
                .project_diagnostic_callable_result(expr.node_id, binding)
        {
            // This name denotes a known written callable, but the binding
            // provides no callable value. Do not try other call targets or
            // use the written shape to check or complete its arguments.
            self.rejected_call_applications += 1;
            self.infer_unconstrained_arguments(args);
            return Some(Type::Unknown);
        }
        let Type::Function {
            params,
            variadic,
            return_type,
            effects,
        } = binding_type
        else {
            return None;
        };
        self.divisor_admission
            .operand_types
            .project_callable_binding_result(
                expr.node_id,
                binding,
                params.len(),
                variadic.is_some(),
            );
        #[cfg(feature = "typing-oracle")]
        self.observe_local_call_target(callee, name, binding_index);
        let type_origin = self.bindings[binding_index].type_origin.clone();
        let call_bound_effect_row = self.bindings[binding_index].call_bound_effect_row.clone();
        let origin = self.local_callable_origin(callee, name, binding_index, effects);
        if crate::types::EffectExpressionResultFacts::for_local(
            Type::Unknown,
            &self.bindings[binding_index],
        )
        .rejects_argument()
        {
            self.record_refused_call_result(expr, &origin);
            // A saved recovery callback still supplies independently known
            // parameter context, but cannot certify invocation or completion.
            self.check_recovery_local_arguments(
                args,
                &params,
                variadic.as_deref(),
                &origin,
                type_origin.as_ref(),
                call_bound_effect_row.as_deref(),
            );
            return Some(*return_type);
        }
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

    #[cfg(feature = "typing-oracle")]
    fn observe_local_call_target(&mut self, callee: &Expr, name: &str, binding_index: usize) {
        if let Some(body) = &mut self.observations
            && let Some(declaration) = self.bindings[binding_index]
                .handler_parameter
                .as_ref()
                .or_else(|| self.local_names.get(name).map(|(key, _)| key))
        {
            body.local_targets
                .insert(callee.node_id, declaration.clone());
        }
    }

    fn local_callable_origin(
        &self,
        callee: &Expr,
        name: &str,
        binding_index: usize,
        effects: Vec<String>,
    ) -> CallOrigin {
        let binding = &self.bindings[binding_index];
        CallOrigin {
            #[cfg(feature = "typing-oracle")]
            runtime_declaration: false,
            #[cfg(feature = "typing-oracle")]
            declaration_package: None,
            #[cfg(feature = "typing-oracle")]
            fixed_alias: None,
            #[cfg(feature = "typing-oracle")]
            schema_callable: None,
            node_id: callee.node_id,
            span: callee.span.clone(),
            declaration_span: None,
            symbol: name.to_owned(),
            effects,
            refused_divisor_return: binding.argument_refusal()
                == crate::semantic_model::ValueRefusal::ZeroDivisor,
            schema_encode: binding.schema_encode_callable,
        }
    }

    fn record_refused_call_result(&mut self, expr: &Expr, origin: &CallOrigin) {
        if origin.refused_divisor_return {
            self.divisor_admission.rejected_results.insert(expr.node_id);
        }
    }

    fn check_recovery_local_arguments(
        &mut self,
        args: &[Expr],
        params: &[Type],
        variadic: Option<&Type>,
        origin: &CallOrigin,
        type_origin: Option<&TypeOrigin>,
        call_bound_effect_row: Option<&str>,
    ) {
        let checked_before = std::mem::take(&mut self.checked_call_types);
        self.begin_binding_inference_transaction();
        self.check_call_arguments_with_origin(
            args,
            params,
            variadic,
            origin,
            type_origin,
            call_bound_effect_row,
        );
        self.rollback_binding_inference_transaction();
        self.finish_ordinary_checked_calls(checked_before, false);
        self.rejected_call_applications += 1;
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
        if let Some(mismatch) = constructor_arity_mismatch(expr, constructor, args.len()) {
            self.diagnostics.push(mismatch.diagnostic);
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

        let conflict = expected.and_then(|expected| {
            self.contextual_receiver_conflict(callee, &expected.ty, &origin, &params, &return_type)
        });
        let contextual_receiver_conflict = conflict.is_some();
        let (params, return_type) = conflict.map_or((params, return_type), |(params, result)| {
            (TypeArgs::from(params), result)
        });
        Some(self.check_ordinary_declared_call(
            expr,
            callee,
            args,
            expected,
            OrdinaryDeclaredCall {
                params,
                variadic,
                return_type,
                origin,
                contextual_receiver_conflict,
            },
        ))
    }

    // Like a generic signature, an independently inferred result may
    // satisfy a wider context. Only an incompatible contextual item is
    // reported as a bound failure on the receiver argument.
    fn contextual_receiver_conflict(
        &self,
        callee: &Expr,
        expected: &Type,
        origin: &CallOrigin,
        params: &[Type],
        return_type: &Type,
    ) -> Option<(Vec<Type>, Type)> {
        let segments = callee.callee_name_path()?;
        let [module, name] = segments else {
            return None;
        };
        if origin.declaration_span.is_some()
            || module != "channel"
            || !crate::effects::is_receive_or_selection(name)
            || is_assignable_with_registry(expected, return_type, &self.environment.adts)
        {
            return None;
        }
        let (contextual_params, contextual_result) =
            crate::effects::concurrency_signature(segments, Some(expected), None, None, None)?;
        (!contextual_result.contains_unknown()
            && contextual_params.as_slice() != params
            && is_assignable_with_registry(expected, &contextual_result, &self.environment.adts))
        .then_some((contextual_params, contextual_result))
    }

    fn check_ordinary_declared_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        call: OrdinaryDeclaredCall,
    ) -> Type {
        let OrdinaryDeclaredCall {
            params,
            variadic,
            return_type,
            origin,
            contextual_receiver_conflict,
        } = call;
        self.record_refused_call_result(expr, &origin);
        // An unresolved source result cannot certify an enclosing argument.
        // Its own inputs still need checking for independent diagnostics and effects.
        if return_type == Type::Unknown && origin.declaration_span.is_some() {
            self.unresolved_call_results += 1;
        }
        let written_arguments = self.declared_call_type_arguments(callee);
        #[cfg(feature = "typing-oracle")]
        self.observe_declared_type_arguments(callee, &origin, &written_arguments);
        let annotations_accepted = written_arguments.is_ok();
        if !annotations_accepted {
            self.rejected_call_applications += 1;
            self.begin_binding_inference_transaction();
        }
        let call_bound_row =
            call_bound_effect_row(&params, variadic.as_ref(), &return_type, &origin.effects);
        let diagnostic_start = self.diagnostics.len();
        let admission = self.check_call_arguments_with_origin(
            args,
            &params,
            variadic.as_ref(),
            &origin,
            None,
            call_bound_row.as_deref(),
        );
        if contextual_receiver_conflict && admission.is_none() {
            self.annotate_contextual_call_diagnostics(diagnostic_start, &[], args, expected);
        }
        if let Some(instantiated_effects) = &admission {
            self.record_call_effects(expr, &origin, instantiated_effects);
        }
        if !annotations_accepted {
            self.rollback_binding_inference_transaction();
        }
        match admission {
            Some(instantiated_effects) if annotations_accepted => self
                .instantiate_checked_row_call(
                    callee,
                    &params,
                    variadic.as_ref(),
                    &return_type,
                    &instantiated_effects,
                ),
            None if call_bound_row.is_some() => Type::Unknown,
            _ => return_type,
        }
    }

    #[cfg(feature = "typing-oracle")]
    fn observe_declared_type_arguments(
        &mut self,
        callee: &Expr,
        origin: &CallOrigin,
        written_arguments: &Result<Option<Vec<Type>>, ()>,
    ) {
        if origin.runtime_declaration
            && origin.symbol == "channel::bounded"
            && let Some(body) = &mut self.observations
        {
            body.observe_type_arguments(
                callee.node_id,
                written_arguments
                    .as_ref()
                    .ok()
                    .and_then(|resolved| resolved.as_deref()),
            );
        }
    }

    fn declared_call_type_arguments(&mut self, callee: &Expr) -> Result<Option<Vec<Type>>, ()> {
        // Compiler-known typed calls can retain a concrete recovery signature
        // for a rejected annotation. Use the generic-call annotation checks in
        // the caller's scope too: name validation alone does not diagnose
        // unknown effect labels or unbound rows in written type arguments.
        if !matches!(callee.kind, ExprKind::TypeApply { .. }) {
            return Ok(None);
        }
        self.parse_explicit_generic_arguments(callee).ok_or(())?;
        crate::call_resolution::generic::explicit_arguments(callee, self.function, self.environment)
            .map(Some)
            .ok_or(())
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
        let admission = crate::types::admission::admit(
            valid_arity,
            inferred.iter().all(|(_, _, _, valid)| *valid),
            inferred
                .iter()
                .map(|(_, expected, actual, _)| (&expected.ty, actual)),
            &row_substitutions,
            &self.environment.adts,
        );
        #[cfg(test)]
        crate::types::admission::assert_agreement(
            "host body",
            valid_arity && valid_arguments,
            &admission,
        );
        let _ = valid_arguments;
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = self.observations.as_mut() {
            body.decision(
                &origin,
                valid_arity,
                admission.as_ref(),
                inferred
                    .iter()
                    .map(|(arg, _, actual, valid)| (*arg, actual, *valid)),
            );
        }
        if let Some(admission) = admission {
            self.record_call_effects(expr, &origin, &admission);
            let return_type = instantiate_effect_rows_in_type(&return_type, &row_substitutions);
            if operation == "state" {
                let Ok(ground) = crate::semantic_model::GroundType::try_from(return_type.clone())
                else {
                    self.reject_incomplete_call_fact(callee);
                    return Some(Type::Unknown);
                };
                self.checked_call_types.state.insert(expr.node_id, ground);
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
