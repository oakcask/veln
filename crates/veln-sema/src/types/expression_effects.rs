use super::effect_inference::EffectsByFunction;
use super::*;

use crate::adt::registry::AdtRegistry;
use crate::effects::{is_stdio_call, prelude_effects, standard_library_effects};

#[derive(Clone)]
pub(super) struct ExprEffectContext<'a> {
    pub(super) retry_generic_arguments: bool,
    // Scoped to a single argument query. Partial nested-call shapes remain
    // available to constraints, but cannot prove this argument was accepted.
    pub(super) incomplete_argument: Option<&'a std::cell::Cell<bool>>,
    pub(super) uses: &'a [UseDecl],
    pub(super) current_module: Option<&'a str>,
    pub(super) current_package: Option<&'a str>,
    pub(super) bindings: &'a [Binding],
    pub(super) adts: &'a AdtRegistry,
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

pub(super) fn handler_for_path<'a>(
    segments: &[String],
    context: &ExprEffectContext<'a>,
) -> Option<&'a HandlerSignature> {
    match segments {
        [name] => context.handlers.iter().find(|handler| {
            handler.name == *name
                && handler.module_name.as_deref() == context.current_module
                && handler.package_name.as_deref() == context.current_package
        }),
        [_, .., name] => {
            let use_decl = imported_use_for_path_in_owner(
                context.uses,
                &segments[..segments.len() - 1],
                context.current_module,
                context.current_package,
            )?;
            context.handlers.iter().find(|handler| {
                handler.name == *name
                    && handler.module_name.as_deref() == Some(use_decl.name.as_str())
                    && handler.package_name == use_decl.resolved_target().package
                    && imported_handler_is_visible(
                        handler,
                        use_decl,
                        context.current_module,
                        context.companion_effect_access_targets,
                    )
            })
        }
        _ => None,
    }
}

pub(super) fn collect_expr_effect_dependencies(
    expr: &Expr,
    context: &ExprEffectContext<'_>,
    dependencies: &mut BTreeSet<EffectDependencyNode>,
) {
    ExprEffectDependencyCollector {
        context,
        dependencies,
    }
    .collect(expr);
}

struct ExprEffectDependencyCollector<'context, 'data, 'output> {
    context: &'context ExprEffectContext<'data>,
    dependencies: &'output mut BTreeSet<EffectDependencyNode>,
}

impl ExprEffectDependencyCollector<'_, '_, '_> {
    fn collect(&mut self, expr: &Expr) {
        // Dependencies are a set of referenced owners. Unlike effect-row
        // instantiation, they need no call or pipeline argument normalization.
        match &expr.kind {
            ExprKind::Handle { body, entries } => self.collect_handle(body, entries),
            ExprKind::NamePath { segments, .. } => self.collect_name_path(segments),
            ExprKind::Begin { .. } | ExprKind::BranchBody { .. } => {}
            _ => expr.for_each_child(&mut |child| self.collect(child)),
        }
    }

    fn collect_all(&mut self, expressions: &[Expr]) {
        for expression in expressions {
            self.collect(expression);
        }
    }

    fn collect_handle(&mut self, body: &Expr, entries: &[veln_ast::HandlerApplication]) {
        for entry in entries {
            self.collect_all(&entry.args);
            if let Some(handler) = handler_for_path(&entry.handler, self.context)
                && handler.visibility != Visibility::Public
            {
                self.dependencies
                    .insert(EffectDependencyNode::PrivateHandler((
                        handler.package_name.clone(),
                        handler.module_name.clone(),
                        handler.name.clone(),
                    )));
            }
        }
        self.collect(body);
    }

    fn collect_name_path(&mut self, segments: &[String]) {
        if let [name] = segments
            && let Some(target) = self
                .context
                .bindings
                .iter()
                .rev()
                .find(|binding| binding.name == *name)
                .and_then(|binding| binding.private_function_value.clone())
        {
            self.dependencies
                .insert(EffectDependencyNode::Function(target));
            return;
        }
        if let Some(signature) = effect_function_signature_path(
            segments,
            self.context,
            self.context.companion_access_targets,
        ) {
            self.dependencies.insert(EffectDependencyNode::Function((
                signature.package_name.clone(),
                signature.module_name.clone(),
                signature.name.clone(),
            )));
        }
    }
}

pub(super) fn collect_expr_effects(
    expr: &Expr,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
    inferred: &mut Vec<String>,
) {
    ExprEffectCollector { context, inferred }.collect(expr, expected);
}

pub(super) fn effect_call_parameter_contexts(
    callee: &Expr,
    args: EffectCallArguments<'_>,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
) -> Option<crate::semantic_model::TypeArgs> {
    ExprEffectCollector {
        context,
        inferred: &mut Vec::new(),
    }
    .collect_call_effects(callee, args, expected)
}

struct ExprEffectCollector<'context, 'data, 'output> {
    context: &'context ExprEffectContext<'data>,
    inferred: &'output mut Vec<String>,
}

impl ExprEffectCollector<'_, '_, '_> {
    fn collect(&mut self, expr: &Expr, expected: Option<&Type>) {
        match &expr.kind {
            ExprKind::Call { callee, args } => {
                self.collect_call(callee, EffectCallArguments::positional(args), expected)
            }
            ExprKind::Binary {
                op: veln_ast::BinaryOp::PipeGreater,
                left,
                right,
            } => self.collect_pipeline(left, right, expected),
            ExprKind::Perform { effect, args, .. } => self.collect_perform(effect, args),
            ExprKind::Handle { body, entries } => self.collect_handle(body, entries, expected),
            ExprKind::Begin { .. } | ExprKind::BranchBody { .. } => {}
            // A comparison's Boolean result is not its operands' context.
            ExprKind::Binary { left, right, .. } => {
                self.collect(left, None);
                self.collect(right, None);
            }
            ExprKind::Match { scrutinee, arms } => {
                self.collect(scrutinee, None);
                let scrutinee_type =
                    value_type_for_effect_expr(scrutinee, self.context).unwrap_or(Type::Unknown);
                for arm in arms {
                    let mut bindings =
                        referenced_private_bindings(&arm.expr, self.context.bindings);
                    collect_effect_pattern_bindings(
                        &arm.pattern,
                        &scrutinee_type,
                        self.context.current_module,
                        self.context.uses,
                        self.context.adts,
                        &mut bindings,
                    );
                    let context = ExprEffectContext {
                        bindings: &bindings,
                        ..self.context.clone()
                    };
                    ExprEffectCollector {
                        context: &context,
                        inferred: self.inferred,
                    }
                    .collect(&arm.expr, expected);
                }
            }
            _ => {
                any_private_constraint_child(expr, expected, &mut |child, child_expected| {
                    self.collect(child, child_expected);
                    false
                });
            }
        }
    }

    fn collect_all<'a>(&mut self, expressions: impl IntoIterator<Item = &'a Expr>) {
        for expression in expressions {
            self.collect(expression, None);
        }
    }

    fn collect_call(
        &mut self,
        callee: &Expr,
        args: EffectCallArguments<'_>,
        expected: Option<&Type>,
    ) {
        let params = self.collect_call_effects(callee, args, expected);
        if callee.callee_name_path().is_none() {
            self.collect(callee, None);
        }
        for (index, argument) in args.iter().enumerate() {
            self.collect(
                argument,
                params.as_ref().and_then(|params| params.get(index)),
            );
        }
    }

    // Resolve only this invocation. The lexical-region traversal uses exactly
    // the same parameter contexts without collecting argument subtrees again.
    fn collect_call_effects(
        &mut self,
        callee: &Expr,
        args: EffectCallArguments<'_>,
        expected: Option<&Type>,
    ) -> Option<crate::semantic_model::TypeArgs> {
        let segments = callee.callee_name_path()?;
        if matches!(callee.kind, ExprKind::TypeApply { .. })
            && let Some(EffectValueType::Function(signature)) =
                effect_value_type_for_expr(callee, self.context)
            && !signature.type_parameters.is_empty()
        {
            let instance = explicit_effect_instance(callee, self.context)?;
            if instance.target_name != signature.target_name {
                return None;
            }
            let effects =
                instantiate_explicit_call_effects(&instance, signature, args, self.context)?;
            self.push_all(&effects);
            Some(instance.params)
        } else {
            self.collect_named_call_effects(segments, args, expected)
        }
    }

    fn collect_named_call_effects(
        &mut self,
        segments: &[String],
        args: EffectCallArguments<'_>,
        expected: Option<&Type>,
    ) -> Option<crate::semantic_model::TypeArgs> {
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
    ) -> Option<crate::semantic_model::TypeArgs> {
        if let [name] = segments
            && local_call_has_bound_effect_row(name, self.context)
        {
            if let Some(effects) = instantiate_local_call_effect_rows(name, args, self.context) {
                self.push_all(&effects);
            }
        } else if let [name] = segments
            && let Some(effects) = lexical_effects_for_bare_callee(
                name,
                self.context.bindings,
                self.context.effects_by_function,
                self.context.current_package,
            )
        {
            self.push_all(effects);
        } else if let Some(effects) = prelude_effects(segments) {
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
        if let [name] = segments
            && let Some(binding) = self.context.bindings.iter().rev().find(|b| b.name == *name)
            && let Type::Function { params, .. } = &binding.ty
        {
            return Some(params.clone());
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

    fn collect_perform(&mut self, effect: &[String], args: &[Expr]) {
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
        self.collect_all(args);
    }

    fn collect_handle(
        &mut self,
        body: &Expr,
        entries: &[veln_ast::HandlerApplication],
        expected: Option<&Type>,
    ) {
        let before_handle = self.inferred.len();
        let mut argument_effects = Vec::with_capacity(entries.len());
        for entry in entries {
            self.collect_all(&entry.args);
            argument_effects.push(self.inferred.split_off(before_handle));
        }
        self.collect(body, expected);
        let body_effects = self.inferred.split_off(before_handle);
        let handlers = entries
            .iter()
            .map(|entry| handler_for_path(&entry.handler, self.context))
            .collect::<Vec<_>>();
        let retained = ordered_handler_effects(&argument_effects, &body_effects, &handlers);
        self.push_all(&retained);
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

// Both the ordinary collector and the separately visited lexical regions must
// introduce the same monomorphic arm bindings. Pattern payloads use the
// scrutinee's resolved ADT owner and arguments, never new quantifiers.
pub(super) fn collect_effect_pattern_bindings(
    pattern: &veln_ast::Pattern,
    ty: &Type,
    current_module: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
    bindings: &mut PrivateBindings,
) {
    match &pattern.kind {
        PatternKind::Constructor { name, args, .. } => {
            let constructor = adts.descriptor_for_type(ty).and_then(|descriptor| {
                adts.constructor_for_descriptor(name, descriptor, current_module, uses)
            });
            for (index, pattern) in args.iter().enumerate() {
                let payload = constructor
                    .and_then(|constructor| {
                        crate::adt::type_operations::payload_type(ty, constructor, index)
                    })
                    .unwrap_or(Type::Unknown);
                collect_effect_pattern_bindings(
                    pattern,
                    &payload,
                    current_module,
                    uses,
                    adts,
                    bindings,
                );
            }
        }
        PatternKind::Record(fields) => {
            for field in fields {
                collect_effect_pattern_bindings(
                    &field.pattern,
                    ty.record_field(&field.name).unwrap_or(&Type::Unknown),
                    current_module,
                    uses,
                    adts,
                    bindings,
                );
            }
        }
        _ => collect_pattern_bindings(pattern, ty, bindings),
    }
}
