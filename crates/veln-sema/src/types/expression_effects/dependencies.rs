use super::*;

pub(in crate::types) fn collect_expr_effect_dependencies(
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
        self.context.bindings.record_defer_reference(expr);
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
            // This graph schedules effect inference, not effect attribution.
            // Include potential dependencies before construction can be checked.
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
            let signature = signature.declaration();
            self.dependencies.insert(EffectDependencyNode::Function((
                signature.package_name.clone(),
                signature.module_name.clone(),
                signature.name.clone(),
            )));
        }
    }
}
