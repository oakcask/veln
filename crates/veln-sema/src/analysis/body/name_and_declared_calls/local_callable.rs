use super::*;

impl FunctionChecker<'_> {
    pub(in crate::analysis::body) fn infer_local_callable_call(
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
        if self.bindings[binding_index].generic_scheme.is_some() {
            return None;
        }
        let binding_type = self.binding_type(binding_index);
        if binding_type == Type::Unknown
            && self.reject_diagnostic_callable(expr, args, binding_index)
        {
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
                &self.bindings[binding_index],
                params.len(),
                variadic.is_some(),
            );
        #[cfg(feature = "typing-oracle")]
        self.observe_local_call_target(callee, name, binding_index);
        Some(self.check_local_callable_application(
            expr,
            callee,
            args,
            binding_index,
            (params, variadic, *return_type),
            self.local_callable_origin(callee, name, binding_index, effects),
        ))
    }

    fn reject_diagnostic_callable(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        binding_index: usize,
    ) -> bool {
        if !self
            .divisor_admission
            .operand_types
            .project_diagnostic_callable_result(
                expr.node_id,
                &self.bindings[binding_index],
                &self.environment.adts,
            )
        {
            return false;
        }
        // This name denotes a written callable type but no callable value.
        // Do not try other targets or use its shape to complete arguments.
        self.rejected_call_applications += 1;
        self.infer_unconstrained_arguments(args);
        true
    }

    fn check_local_callable_application(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        binding_index: usize,
        (params, variadic, return_type): (TypeArgs, Option<Box<Type>>, Type),
        origin: CallOrigin,
    ) -> Type {
        let type_origin = self.bindings[binding_index].type_origin.clone();
        let call_bound_effect_row = self.bindings[binding_index].call_bound_effect_row.clone();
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
            return return_type;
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
            return self.instantiate_checked_row_call(
                callee,
                &params,
                variadic.as_deref(),
                &return_type,
                &instantiated_effects,
            );
        }
        if call_bound_effect_row.is_some() {
            Type::Unknown
        } else {
            return_type
        }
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
}
