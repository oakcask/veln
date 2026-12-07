use super::effect_inference::EffectsByFunction;
use super::*;

use crate::adt::registry::AdtRegistry;
use crate::effects::{is_stdio_call, prelude_effects, standard_library_effects};

pub(super) struct ExprEffectContext<'a> {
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
        match &expr.kind {
            ExprKind::Call { callee, args } => self.collect_call(callee, args),
            ExprKind::Binary {
                op: veln_ast::BinaryOp::PipeGreater,
                left,
                right,
            } => self.collect_pipeline(left, right),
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

    fn collect_call(&mut self, callee: &Expr, args: &[Expr]) {
        if let Some(segments) = callee.callee_name_path() {
            self.collect_name_path(segments);
        } else {
            self.collect(callee);
        }
        self.collect_all(args);
    }

    fn collect_pipeline(&mut self, left: &Expr, right: &Expr) {
        let ExprKind::Call { callee, args } = &right.kind else {
            self.collect(left);
            self.collect(right);
            return;
        };
        if !matches!(callee.kind, ExprKind::NamePath { .. }) {
            self.collect(left);
            self.collect(right);
            return;
        }
        let mut piped_args = Vec::with_capacity(args.len() + 1);
        piped_args.push(left.clone());
        piped_args.extend(args.iter().cloned());
        self.collect_call(callee, &piped_args);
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
    context: &ExprEffectContext<'_>,
    inferred: &mut Vec<String>,
) {
    ExprEffectCollector { context, inferred }.collect(expr);
}

struct ExprEffectCollector<'context, 'data, 'output> {
    context: &'context ExprEffectContext<'data>,
    inferred: &'output mut Vec<String>,
}

impl ExprEffectCollector<'_, '_, '_> {
    fn collect(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Call { callee, args } => self.collect_call(callee, args),
            ExprKind::Binary {
                op: veln_ast::BinaryOp::PipeGreater,
                left,
                right,
            } => self.collect_pipeline(left, right),
            ExprKind::Perform { effect, args, .. } => self.collect_perform(effect, args),
            ExprKind::Handle { body, entries } => self.collect_handle(body, entries),
            ExprKind::Begin { .. } | ExprKind::BranchBody { .. } => {}
            _ => expr.for_each_child(&mut |child| self.collect(child)),
        }
    }

    fn collect_all(&mut self, expressions: &[Expr]) {
        for expression in expressions {
            self.collect(expression);
        }
    }

    fn collect_call(&mut self, callee: &Expr, args: &[Expr]) {
        let Some(segments) = callee.callee_name_path() else {
            self.collect(callee);
            self.collect_all(args);
            return;
        };
        if matches!(callee.kind, ExprKind::TypeApply { .. })
            && let Some(signature) = effect_function_signature_path(
                segments,
                self.context,
                self.context.companion_access_targets,
            )
            && !matches!(segments, [name] if self.context.bindings.iter().any(|binding| binding.name == *name))
            && !signature.type_parameters.is_empty()
        {
            if let Some(instance) = self.context.explicit_calls.get(
                callee,
                self.context.current_module,
                self.context.current_package,
            ) && instance.target_name == signature.target_name
                && let Some(effects) =
                    instantiate_explicit_call_effects(instance, signature, args, self.context)
            {
                self.push_all(&effects);
            }
        } else {
            self.collect_named_call_effects(segments, args);
        }
        self.collect_all(args);
    }

    fn collect_named_call_effects(&mut self, segments: &[String], args: &[Expr]) {
        if segments.len() > 1
            && let Some(signature) = effect_function_signature_path(
                segments,
                self.context,
                self.context.companion_access_targets,
            )
        {
            if let Some(effects) = instantiate_call_effect_rows(signature, args, self.context) {
                self.push_all(&effects);
            }
            return;
        }
        if self.collect_builtin_call_effects(segments, args) {
            return;
        }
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
            if let Some(effects) = instantiate_call_effect_rows(signature, args, self.context) {
                self.push_all(&effects);
            }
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
    }

    fn collect_builtin_call_effects(&mut self, segments: &[String], args: &[Expr]) -> bool {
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

    fn collect_pipeline(&mut self, left: &Expr, right: &Expr) {
        let ExprKind::Call { callee, args } = &right.kind else {
            self.collect(left);
            self.collect(right);
            return;
        };
        if !matches!(callee.kind, ExprKind::NamePath { .. }) {
            self.collect(left);
            self.collect(right);
            return;
        }
        let mut piped_args = Vec::with_capacity(args.len() + 1);
        piped_args.push(left.clone());
        piped_args.extend(args.iter().cloned());
        self.collect_call(callee, &piped_args);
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

    fn collect_handle(&mut self, body: &Expr, entries: &[veln_ast::HandlerApplication]) {
        let before_handle = self.inferred.len();
        let mut argument_effects = Vec::with_capacity(entries.len());
        for entry in entries {
            self.collect_all(&entry.args);
            argument_effects.push(self.inferred.split_off(before_handle));
        }
        self.collect(body);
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
