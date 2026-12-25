mod dependencies;
mod http2_join;

pub(super) use dependencies::collect_expr_effect_dependencies;
use http2_join::is_http2_join_path;

use super::effect_inference::EffectsByFunction;
use super::*;

use crate::adt::registry::AdtRegistry;
use crate::effects::{is_stdio_call, prelude_effects, standard_library_effects};

#[derive(Clone)]
pub(super) struct ExprEffectContext<'a> {
    pub(super) in_defer: bool,
    pub(super) http2_spawns: Option<&'a CheckedHttp2Spawns>,
    pub(super) retry_generic_arguments: bool,
    // Scoped to a single argument query. Partial nested-call shapes remain
    // available to constraints, but cannot prove this argument was accepted.
    pub(super) incomplete_argument: Option<&'a std::cell::Cell<bool>>,
    pub(super) uses: &'a [UseDecl],
    pub(super) current_module: Option<&'a str>,
    pub(super) current_package: Option<&'a str>,
    pub(super) bindings: &'a PrivateBindings,
    pub(super) adts: &'a AdtRegistry,
    pub(super) value_environment: &'a EffectModuleValues<'a>,
    pub(super) functions: &'a [FunctionSignature],
    pub(super) function_lookup: &'a EffectFunctionIndex,
    pub(super) explicit_calls: &'a Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    pub(super) argument_types: &'a std::cell::OnceCell<CheckedEffectArgumentTypes>,
    pub(super) effects_by_function: &'a EffectsByFunction,
    pub(super) companion_access_targets: &'a BTreeMap<String, String>,
    pub(super) companion_effect_access_targets: &'a BTreeMap<String, CompanionAccessTarget>,
    pub(super) user_effects: &'a [EffectSignature],
    pub(super) handlers: &'a [HandlerSignature],
}

impl<'a> ExprEffectContext<'a> {
    pub(super) fn argument_declarations(&self) -> EffectArgumentDeclarations<'a> {
        EffectArgumentDeclarations {
            in_defer: self.in_defer,
            in_http2_join_arguments: self.http2_spawns.is_some(),
            value_environment: self.value_environment,
            functions: EffectFunctionResolver::new(self),
            effects: self.user_effects,
            handlers: self.handlers,
            companion_access_targets: self.companion_effect_access_targets,
        }
    }
}

pub(super) fn handler_for_path<'a>(
    segments: &[String],
    context: &ExprEffectContext<'a>,
) -> Option<&'a HandlerSignature> {
    handler_for_path_in_owner(
        segments,
        context.uses,
        context.current_module,
        context.current_package,
        context.handlers,
        context.companion_effect_access_targets,
    )
}

pub(in crate::types) fn handler_for_path_in_owner<'a>(
    segments: &[String],
    uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    handlers: &'a [HandlerSignature],
    companion_access_targets: &BTreeMap<String, CompanionAccessTarget>,
) -> Option<&'a HandlerSignature> {
    match segments {
        [name] => handlers.iter().find(|handler| {
            handler.name == *name
                && handler.module_name.as_deref() == current_module
                && handler.package_name.as_deref() == current_package
        }),
        [_, .., name] => {
            let use_decl = imported_use_for_path_in_owner(
                uses,
                &segments[..segments.len() - 1],
                current_module,
                current_package,
            )?;
            handlers.iter().find(|handler| {
                handler.name == *name
                    && handler.module_name.as_deref() == Some(use_decl.name.as_str())
                    && handler.package_name == use_decl.resolved_target().package
                    && imported_handler_is_visible(
                        handler,
                        use_decl,
                        current_module,
                        companion_access_targets,
                    )
            })
        }
        _ => None,
    }
}

pub(super) fn collect_expr_effects(
    expr: &Expr,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
    inferred: &mut Vec<String>,
) {
    ExprEffectCollector {
        context,
        inferred,
        lexical_numeric_shapes: Default::default(),
    }
    .collect(expr, expected);
}

pub(super) fn effect_call_context(
    callee: &Expr,
    args: EffectCallArguments<'_>,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
) -> Option<EffectCallContext> {
    ExprEffectCollector {
        lexical_numeric_shapes: Default::default(),
        context,
        inferred: &mut Vec::new(),
    }
    .collect_call_effects(callee, args, expected)
}

struct ExprEffectCollector<'context, 'data, 'output> {
    context: &'context ExprEffectContext<'data>,
    inferred: &'output mut Vec<String>,
    lexical_numeric_shapes: crate::operator_rules::LexicalNumericShapes,
}

impl ExprEffectCollector<'_, '_, '_> {
    fn collect(&mut self, expr: &Expr, expected: Option<&Type>) {
        let previous = self.lexical_numeric_shapes.enter(expr, |name| {
            self.context
                .bindings
                .visible_index(name)
                .map(|index| self.context.bindings[index].ty.clone())
        });
        self.collect_in_numeric_region(expr, expected);
        if let Some(previous) = previous {
            self.lexical_numeric_shapes = *previous;
        }
    }

    fn collect_in_numeric_region(&mut self, expr: &Expr, expected: Option<&Type>) {
        self.context.bindings.record_defer_reference(expr);
        match &expr.kind {
            ExprKind::Call { callee, args } => {
                self.collect_call(callee, EffectCallArguments::positional(args), expected)
            }
            ExprKind::Binary {
                op: veln_ast::BinaryOp::PipeGreater,
                left,
                right,
            } => self.collect_pipeline(left, right, expected),
            ExprKind::Perform {
                effect,
                operation,
                args,
                ..
            } => self.collect_perform(effect, operation, args),
            ExprKind::Handle { body, entries } => {
                self.collect_handle(expr, body, entries, expected)
            }
            ExprKind::Begin { .. } | ExprKind::BranchBody { .. } => {}
            ExprKind::Binary { left, right, .. } => {
                let operand = effect_operator_operand_type(
                    expr,
                    expected,
                    self.context,
                    Some(&self.lexical_numeric_shapes),
                );
                self.collect(
                    left,
                    crate::operator_rules::operand_expected_type(left, operand.as_ref()),
                );
                self.collect(
                    right,
                    crate::operator_rules::operand_expected_type(right, operand.as_ref()),
                );
            }
            ExprKind::Prefix { expr: inner, .. } => {
                let operand = effect_operator_operand_type(
                    expr,
                    expected,
                    self.context,
                    Some(&self.lexical_numeric_shapes),
                );
                self.collect(
                    inner,
                    crate::operator_rules::operand_expected_type(inner, operand.as_ref()),
                );
            }
            ExprKind::Match { scrutinee, arms } => {
                self.collect_match(expr, scrutinee, arms, expected)
            }
            ExprKind::SchemaEncode { schema, value } => self.collect_schema_encode(schema, value),
            _ => {
                any_private_constraint_child(expr, expected, &mut |child, child_expected| {
                    self.collect(child, child_expected);
                    false
                });
            }
        }
    }

    fn collect_match(
        &mut self,
        expr: &Expr,
        scrutinee: &Expr,
        arms: &[veln_ast::MatchArm],
        expected: Option<&Type>,
    ) {
        let input = effect_match_scrutinee_context(scrutinee, arms, self.context);
        let context = ExprEffectContext {
            bindings: input
                .as_ref()
                .and_then(|input| input.bindings())
                .unwrap_or(self.context.bindings),
            ..self.context.clone()
        };
        let scrutinee_expected = input.as_ref().and_then(|input| input.params().first());
        ExprEffectCollector {
            lexical_numeric_shapes: Default::default(),
            context: &context,
            inferred: self.inferred,
        }
        .collect(scrutinee, scrutinee_expected);
        let result_facts = result_facts_for_effect_expr(scrutinee, scrutinee_expected, &context);
        let scrutinee_type = scrutinee_expected
            .cloned()
            .or_else(|| value_type_for_effect_expr(scrutinee, &context))
            .unwrap_or_else(|| result_facts.ty.clone());
        let mut bindings = referenced_private_bindings(expr, context.bindings);
        bindings.match_refinements.prepare_module_root(
            scrutinee,
            Some(context.value_environment),
            context.current_module,
            context.current_package,
        );
        let mut scope = result_facts.with_match_scope(PrivateMatchScope::new(
            scrutinee,
            scrutinee_type,
            &mut bindings,
            context.current_module,
            context.adts,
        ));
        self.collect_match_arms(arms, expected, &context, &mut bindings, &mut scope);
    }

    fn collect_match_arms(
        &mut self,
        arms: &[veln_ast::MatchArm],
        expected: Option<&Type>,
        context: &ExprEffectContext<'_>,
        bindings: &mut PrivateBindings,
        scope: &mut PrivateMatchScope,
    ) {
        for arm in arms {
            let binding_count = bindings.len();
            let frames = bindings.match_refinements.frame_count();
            scope.bind_arm(
                &arm.pattern,
                bindings,
                context.current_module,
                context.uses,
                context.adts,
            );
            let arm_context = ExprEffectContext {
                bindings,
                ..context.clone()
            };
            ExprEffectCollector {
                lexical_numeric_shapes: Default::default(),
                context: &arm_context,
                inferred: self.inferred,
            }
            .collect(&arm.expr, expected);
            bindings.match_refinements.restore(frames);
            bindings.truncate(binding_count);
        }
    }

    fn collect_schema_encode(&mut self, schema: &[String], value: &Expr) {
        let input = effect_schema_encode_context(schema, value, self.context);
        let context = ExprEffectContext {
            bindings: input
                .as_ref()
                .and_then(|input| input.bindings())
                .unwrap_or(self.context.bindings),
            ..self.context.clone()
        };
        ExprEffectCollector {
            lexical_numeric_shapes: Default::default(),
            context: &context,
            inferred: self.inferred,
        }
        .collect(
            value,
            input.as_ref().and_then(|input| input.params().first()),
        );
    }

    fn collect_call(
        &mut self,
        callee: &Expr,
        args: EffectCallArguments<'_>,
        expected: Option<&Type>,
    ) {
        let call = self.collect_call_effects(callee, args, expected);
        if callee.callee_name_path().is_none() {
            self.collect(callee, None);
        }
        // The capture belongs to this accepted invocation only. Rejected
        // calls still collect independent argument effects in the old state.
        let context = ExprEffectContext {
            http2_spawns: self
                .context
                .http2_spawns
                .or_else(|| call.as_ref().and_then(EffectCallContext::http2_spawns)),
            bindings: call
                .as_ref()
                .and_then(|call| call.bindings())
                .unwrap_or(self.context.bindings),
            ..self.context.clone()
        };
        let mut collector = ExprEffectCollector {
            lexical_numeric_shapes: Default::default(),
            context: &context,
            inferred: self.inferred,
        };
        for (index, argument) in args.iter().enumerate() {
            collector.collect(
                argument,
                call.as_ref().and_then(|call| call.params().get(index)),
            );
        }
    }

    // Resolve only this invocation. The lexical-region traversal uses exactly
    // the same parameter and binding contexts without collecting arguments again.
    fn collect_call_effects(
        &mut self,
        callee: &Expr,
        args: EffectCallArguments<'_>,
        expected: Option<&Type>,
    ) -> Option<EffectCallContext> {
        self.context.bindings.record_defer_reference(callee);
        let segments = callee.callee_name_path()?;
        if let Some(signature) = self
            .context
            .http2_spawns
            .and_then(|spawns| spawns.get(&callee.node_id))
        {
            self.push_all(&signature.origin.effects);
            return Some(EffectCallContext::parameters(signature.params.clone()));
        }
        if effect_value_type_for_expr(callee, self.context).is_none()
            && let Some((_, call)) = effect_constructor_call(
                callee,
                args,
                expected.unwrap_or(&Type::Unknown),
                self.context,
            )
        {
            return Some(call);
        }
        if matches!(callee.kind, ExprKind::TypeApply { .. })
            && let Some(EffectValueType::Function(signature)) =
                effect_value_type_for_expr(callee, self.context)
            && !signature.type_parameters.is_empty()
        {
            let Some(instance) = explicit_effect_instance(callee, self.context) else {
                // Recover only the parameter-checking path admitted by the
                // body, preserving individually known written substitutions.
                let arguments = self.context.explicit_calls.recovery_arguments(
                    callee,
                    signature,
                    self.context.current_module,
                    self.context.current_package,
                    self.context.bindings.caller(),
                )?;
                return Some(recovered_explicit_argument_context(
                    signature,
                    arguments,
                    args.len(),
                ));
            };
            if instance.target_name != signature.target_name {
                return None;
            }
            let (effects, call) = instantiate_explicit_call_effects(
                &instance,
                signature,
                args,
                self.context,
                expected,
            )?;
            self.push_all(&effects);
            Some(call)
        } else if matches!(callee.kind, ExprKind::NamePath { .. }) || !is_http2_join_path(segments)
        {
            self.collect_named_call_effects(segments, args, expected)
        } else {
            // This private compiler adapter has no written type-argument form.
            None
        }
    }

    fn collect_named_call_effects(
        &mut self,
        segments: &[String],
        args: EffectCallArguments<'_>,
        expected: Option<&Type>,
    ) -> Option<EffectCallContext> {
        if let [name] = segments
            && let Some(scheme) = self
                .context
                .bindings
                .iter()
                .rev()
                .find(|binding| binding.name == *name)
                .and_then(|binding| binding.generic_scheme.as_deref())
        {
            let (effects, params) =
                instantiate_call_effect_rows(scheme, args, expected, self.context)?;
            self.push_all(&effects);
            return Some(params);
        }
        if segments.len() > 1
            && let Some(signature) = effect_function_signature_path(
                segments,
                self.context,
                self.context.companion_access_targets,
            )
        {
            let (effects, params) =
                instantiate_call_effect_rows(signature, args, expected, self.context)?;
            self.push_all(&effects);
            return Some(params);
        }
        if self.collect_builtin_call_effects(segments, args) {
            return None;
        }
        self.collect_lexical_call_effects(segments, args, expected)
    }

    // After scheme, qualified declaration, and builtin dispatch, lexical values
    // take precedence over bare declarations and imported fallback paths.
    fn collect_lexical_call_effects(
        &mut self,
        segments: &[String],
        args: EffectCallArguments<'_>,
        expected: Option<&Type>,
    ) -> Option<EffectCallContext> {
        if let [name] = segments
            && let Some(binding) = self.context.bindings.iter().rev().find(|b| b.name == *name)
        {
            // A lexical monotype shadows declarations even when its invocation
            // is rejected. Publish effects and completed captures together.
            if !matches!(binding.ty, Type::Function { .. }) {
                return None;
            }
            let (effects, call) = instantiate_local_call_effect_rows(name, args, self.context)?;
            self.push_all(&effects);
            return Some(call);
        } else if is_http2_join_path(segments) {
            // Resolve private access independently of the argument count so
            // arity rejection doesn't bypass evaluation of supplied operands.
            let adapter = crate::source_less_lookup::compiler_adapter_symbol_in_package(
                crate::standard_symbols::HTTP2_JOIN_WITH_NETWORK_CLEANUP,
                self.context.current_package,
            )?;
            return self.collect_http2_join_effects(args, adapter.effects);
        } else if let Some(effects) =
            prelude_effects(segments, args.len(), self.context.current_package)
        {
            for effect in effects {
                push_unique_effect(self.inferred, effect);
            }
        } else if let Some(signature) = effect_function_signature_path(
            segments,
            self.context,
            self.context.companion_access_targets,
        ) {
            let (effects, params) =
                instantiate_call_effect_rows(signature, args, expected, self.context)?;
            self.push_all(&effects);
            return Some(params);
        } else {
            if let Some(effects) = effects_for_callee_path(
                segments,
                self.context.uses,
                self.context.current_module,
                self.context.current_package,
                self.context.bindings,
                self.context.effects_by_function,
                self.context.companion_access_targets,
            ) {
                self.push_all(effects);
            }
        }
        None
    }

    fn collect_builtin_call_effects(
        &mut self,
        segments: &[String],
        args: EffectCallArguments<'_>,
    ) -> bool {
        if is_stdio_call(segments) {
            push_unique_effect(self.inferred, "stdio");
        } else if self.context.http2_spawns.is_some()
            && crate::effects::task_creation_call(segments)
        {
            // A checked adapter argument supplied no admitted spawn. Still
            // traverse the operands for their own evaluation effects.
        } else if let Some(effects) = concurrency_effects_for_call(segments, args, self.context) {
            self.push_all(&effects);
        } else if let Some(effects) = standard_library_effects(segments) {
            for effect in effects {
                push_unique_effect(self.inferred, effect);
            }
        } else {
            return false;
        }
        true
    }

    fn collect_pipeline(&mut self, left: &Expr, right: &Expr, expected: Option<&Type>) {
        let ExprKind::Call { callee, args } = &right.kind else {
            self.collect(left, None);
            self.collect(right, None);
            return;
        };
        if !matches!(callee.kind, ExprKind::NamePath { .. }) {
            self.collect(left, None);
            self.collect(right, None);
            return;
        }
        self.collect_call(
            callee,
            EffectCallArguments {
                piped: Some(left),
                positional: args,
            },
            expected,
        );
    }

    fn collect_perform(&mut self, effect: &[String], operation: &str, args: &[Expr]) {
        if let Some(label) = canonical_user_effect_label(
            effect,
            self.context.uses,
            self.context.current_module,
            self.context.current_package,
            self.context.user_effects,
            self.context.companion_effect_access_targets,
        ) {
            push_unique_effect(self.inferred, &label);
        }
        let call = effect_perform_context(effect, operation, args, self.context);
        let context = ExprEffectContext {
            bindings: call
                .as_ref()
                .and_then(|call| call.bindings())
                .unwrap_or(self.context.bindings),
            ..self.context.clone()
        };
        let mut collector = ExprEffectCollector {
            lexical_numeric_shapes: Default::default(),
            context: &context,
            inferred: self.inferred,
        };
        for (index, arg) in args.iter().enumerate() {
            collector.collect(arg, call.as_ref().and_then(|call| call.params().get(index)));
        }
    }

    fn collect_handle(
        &mut self,
        expr: &Expr,
        body: &Expr,
        entries: &[veln_ast::HandlerApplication],
        expected: Option<&Type>,
    ) {
        let before_handle = self.inferred.len();
        let mut argument_effects = Vec::with_capacity(entries.len());
        // Capture the handle's referenced locals lazily, only when an accepted
        // construction completes a monotype needed by later entries or the body.
        let mut bindings: Option<PrivateBindings> = None;
        for entry in entries {
            self.collect_handler_arguments(expr, entry, &mut bindings);
            argument_effects.push(self.inferred.split_off(before_handle));
        }
        let context = ExprEffectContext {
            bindings: bindings.as_ref().unwrap_or(self.context.bindings),
            ..self.context.clone()
        };
        ExprEffectCollector {
            lexical_numeric_shapes: Default::default(),
            context: &context,
            inferred: self.inferred,
        }
        .collect(body, expected);
        let body_effects = self.inferred.split_off(before_handle);
        let handlers = entries
            .iter()
            .map(|entry| handler_for_path(&entry.handler, self.context))
            .collect::<Vec<_>>();
        let retained = ordered_handler_effects(&argument_effects, &body_effects, &handlers);
        self.push_all(&retained);
    }

    fn collect_handler_arguments(
        &mut self,
        expr: &Expr,
        entry: &veln_ast::HandlerApplication,
        bindings: &mut Option<PrivateBindings>,
    ) {
        let context = ExprEffectContext {
            bindings: bindings.as_ref().unwrap_or(self.context.bindings),
            ..self.context.clone()
        };
        let call = effect_handler_context(entry, &context);
        if let Some(call) = &call
            && call.bindings().is_some()
        {
            call.complete_bindings(
                bindings.get_or_insert_with(|| {
                    referenced_private_bindings(expr, self.context.bindings)
                }),
            );
        }
        let context = ExprEffectContext {
            bindings: bindings.as_ref().unwrap_or(self.context.bindings),
            ..self.context.clone()
        };
        let mut collector = ExprEffectCollector {
            lexical_numeric_shapes: Default::default(),
            context: &context,
            inferred: self.inferred,
        };
        for (index, arg) in entry.args.iter().enumerate() {
            collector.collect(arg, call.as_ref().and_then(|call| call.params().get(index)));
        }
    }

    fn push_all(&mut self, effects: &[String]) {
        for effect in effects {
            push_unique_effect(self.inferred, effect);
        }
    }
}

fn ordered_handler_effects(
    argument_effects: &[Vec<String>],
    body_effects: &[String],
    handlers: &[Option<&HandlerSignature>],
) -> Vec<String> {
    let mut first_handler_by_effect = HashMap::new();
    for (index, handler) in handlers.iter().enumerate() {
        if let Some(handler) = handler {
            first_handler_by_effect
                .entry(handler.effect.as_str())
                .or_insert(index);
        }
    }

    let mut retained = Vec::new();
    let mut retained_set = HashSet::new();
    let mut retain_at = |effect: &str, index: usize| {
        if first_handler_by_effect
            .get(effect)
            .is_some_and(|first_handler| *first_handler < index)
        {
            return;
        }
        if retained_set.insert(effect.to_string()) {
            retained.push(effect.to_string());
        }
    };

    for (index, effects) in argument_effects.iter().enumerate() {
        for effect in effects {
            retain_at(effect, index);
        }
    }
    for effect in body_effects {
        retain_at(effect, handlers.len());
    }
    for (index, handler) in handlers.iter().enumerate().rev() {
        if let Some(handler) = handler {
            for effect in &handler.effects {
                retain_at(effect, index);
            }
        }
    }
    retained
}
