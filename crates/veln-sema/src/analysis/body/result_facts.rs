use std::cell::RefCell;

use super::*;
use crate::types::EffectExpressionResultFacts;

#[derive(Default)]
pub(super) struct CheckedDivisorResults {
    nodes: BTreeSet<NodeId>,
    // Only misses are cached, and only for this insertion-only set's size.
    // A replay can record a refusal in a previously clean subtree.
    misses: RefCell<HashMap<NodeId, usize>>,
}

impl CheckedDivisorResults {
    pub(super) fn insert(&mut self, node: NodeId) {
        self.nodes.insert(node);
    }

    pub(super) fn contains(&self, node: &NodeId) -> bool {
        self.nodes.contains(node)
    }

    fn subtree_contains_rejection(&self, expr: &Expr) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let generation = self.nodes.len();
        let mut misses = self.misses.borrow_mut();
        if misses.get(&expr.node_id) == Some(&generation) {
            return false;
        }
        let mut pending = vec![(expr, false)];
        while let Some((value, visited_children)) = pending.pop() {
            if visited_children {
                // Every child was either a known miss or checked by this walk.
                misses.insert(value.node_id, generation);
                continue;
            }
            if self.contains(&value.node_id) {
                return true;
            }
            pending.push((value, true));
            value.for_each_child(&mut |child| {
                if misses.get(&child.node_id) != Some(&generation) {
                    pending.push((child, false));
                }
            });
        }
        false
    }
}

#[derive(Default)]
pub(super) struct ArgumentRefusal {
    pub(super) evaluation: bool,
    pub(super) selected_recovery: crate::semantic_model::ResultRecovery,
    pub(super) whole_value: bool,
}

impl FunctionChecker<'_> {
    // Keep result-fact and scratch-binding payloads off recursive call frames.
    #[inline(never)]
    pub(super) fn expression_argument_refusal(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> ArgumentRefusal {
        if !self.expression_has_negative_input(expr) {
            return ArgumentRefusal::default();
        }
        let facts = self.query_recovery_facts(expr, expected);
        ArgumentRefusal {
            evaluation: facts.rejects_argument(),
            selected_recovery: facts.selected_argument_recovery(),
            whole_value: facts.rejects_whole_value(),
        }
    }

    pub(super) fn argument_has_refused_divisor(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> bool {
        // Checked nodes include direct divisions and calls to a declaration
        // with a refused return. Transported locals need their value facts.
        self.divisor_admission
            .rejected_results
            .subtree_contains_rejection(expr)
            || (self.expression_has_negative_input(expr)
                && self
                    .query_recovery_facts(expr, expected)
                    .refuses_divisor_input())
    }

    // A fully refused lexical value still has a diagnostic shape, but a
    // comparison against that shape would report a second failure. Partial
    // aggregate recovery does not erase independent shape checks.
    pub(super) fn expression_value_is_wholly_rejected(&self, expr: &Expr, expected: &Type) -> bool {
        self.expression_has_negative_input(expr)
            && self
                .query_recovery_facts(expr, Some(expected))
                .rejects_whole_value()
    }

    pub(super) fn bind_pattern_result_facts(
        &mut self,
        facts: &EffectExpressionResultFacts,
        pattern: &Pattern,
        ty: &Type,
        binding_start: usize,
    ) {
        let bindings = &mut self.bindings[binding_start..];
        facts.apply_to_pattern(pattern, ty, bindings);
        for binding in bindings
            .iter()
            .filter(|binding| Self::binding_has_recovery(binding))
        {
            *self
                .recovered_binding_names
                .entry(binding.name.clone())
                .or_default() += 1;
        }
    }

    pub(super) fn binding_has_recovery(binding: &Binding) -> bool {
        binding.argument_refusal() != crate::semantic_model::ValueRefusal::None
    }

    #[inline(never)]
    fn expression_has_negative_input(&self, expr: &Expr) -> bool {
        if self
            .divisor_admission
            .rejected_results
            .subtree_contains_rejection(expr)
        {
            return true;
        }
        if self.recovered_binding_names.is_empty() {
            return false;
        }
        let mut visible_recovery = |name: &str| {
            self.visible_binding_index(name)
                .is_some_and(|index| Self::binding_has_recovery(&self.bindings[index]))
        };
        // Reuse syntax summaries, not acceptance from a different lexical
        // scope. With no referenced recovered name, skip the subtree walk.
        if !self.lexical_numeric_shapes.dependencies().references_any(
            expr,
            self.recovered_binding_names.keys().map(String::as_str),
            &mut visible_recovery,
        ) {
            return false;
        }
        // The syntax index also includes pattern declarations (for lexical
        // capture). A declaration alone does not read the recovered binding.
        let mut pending = vec![expr];
        while let Some(value) = pending.pop() {
            if let ExprKind::NamePath { segments, .. } = &value.kind
                && let [name] = segments.as_slice()
                && visible_recovery(name)
            {
                return true;
            }
            value.for_each_child(&mut |child| pending.push(child));
        }
        false
    }

    // The shallow generic probe can synthesize Bool for a comparison without
    // looking at its operands. Before publishing that bound, check possible
    // divisor sources even when none of their nodes has been checked yet.
    pub(super) fn probe_value_has_divisor_recovery(
        &mut self,
        expr: &Expr,
        expected: &Type,
    ) -> bool {
        self.may_contain_probe_divisor_source(expr)
            && self
                .query_expression_result_facts(expr, Some(expected), false)
                .rejects_value()
    }

    #[inline(never)]
    fn may_contain_probe_divisor_source(&mut self, expr: &Expr) -> bool {
        // Cache the syntax predicate, not a context-sensitive rejection.
        // Overlapping generic probes share the same iterative traversal.
        let mut pending = vec![(expr, false)];
        while let Some((value, visited)) = pending.pop() {
            if self
                .divisor_admission
                .probe_candidates
                .contains_key(&value.node_id)
            {
                continue;
            }
            if !visited {
                pending.push((value, true));
                value.for_each_child(&mut |child| pending.push((child, false)));
                continue;
            }
            let direct = match &value.kind {
                ExprKind::Binary { op, right, .. } => {
                    !self.is_module_value_initializer
                        && self.divisor_admission.constants.is_zero_divisor(*op, right)
                }
                ExprKind::NamePath { segments, .. } => segments
                    .last()
                    .is_some_and(|name| self.environment.could_name_refused_divisor_function(name)),
                _ => false,
            };
            let candidate = direct
                || value
                    .try_for_each_child(&mut |child| {
                        if self.divisor_admission.probe_candidates[&child.node_id] {
                            std::ops::ControlFlow::Break(())
                        } else {
                            std::ops::ControlFlow::Continue(())
                        }
                    })
                    .is_break();
            self.divisor_admission
                .probe_candidates
                .insert(value.node_id, candidate);
        }
        self.divisor_admission.probe_candidates[&expr.node_id]
    }

    pub(super) fn expression_result_facts(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        failed_producer: bool,
    ) -> EffectExpressionResultFacts {
        // Admitted expressions without refused inputs have no negative
        // paths to transport. Do not recheck a clean numeric/call tree merely
        // because an unrelated source prefix failed.
        if !self.expression_has_negative_input(expr)
            && (!failed_producer || !self.failed_producer_may_have_recovery(expr))
        {
            return EffectExpressionResultFacts::clean();
        }
        self.query_recovery_facts(expr, expected)
    }

    fn query_recovery_facts(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> EffectExpressionResultFacts {
        if let Some(facts) = EffectExpressionResultFacts::leaf(expr) {
            return facts;
        }
        if let ExprKind::NamePath { segments, .. } = &expr.kind
            && let [name] = segments.as_slice()
            && let Some(index) = self.visible_binding_index(name)
            && self.bindings[index].generic_scheme.is_none()
            && !self.bindings[index].ty.contains_unknown()
            && crate::types::empty_record_dictionary_context(&self.bindings[index].ty, expected)
                .is_none()
        {
            return EffectExpressionResultFacts::for_local(
                self.binding_type(index),
                &self.bindings[index],
            );
        }
        // An ordinary nullary declaration has no argument provenance. A
        // refused omitted return is the exception: there is no admitted value.
        if let ExprKind::Call { callee, args } = &expr.kind
            && args.is_empty()
            && !self
                .divisor_admission
                .rejected_results
                .contains(&expr.node_id)
            && let ExprKind::NamePath { segments, .. } = &callee.kind
            && !matches!(segments.as_slice(), [name] if self.visible_binding_index(name).is_some())
        {
            return EffectExpressionResultFacts::clean();
        }
        self.query_expression_result_facts(expr, expected, self.retry_generic_arguments)
    }

    // Ordinary constructor/type recovery cannot invent a scheme selection.
    // Query failed producers with possible scheme selection or a checked
    // refusal. The query tracks which result paths depend on the failure; an
    // independent field or tail is not itself a rejected value.
    #[inline(never)]
    fn failed_producer_may_have_recovery(&self, expr: &Expr) -> bool {
        let mut pending = vec![expr];
        while let Some(value) = pending.pop() {
            if self
                .divisor_admission
                .rejected_results
                .contains(&value.node_id)
                || self
                    .divisor_admission
                    .operand_types
                    .has_extra_result(value.node_id, &self.environment.adts)
            {
                return true;
            }
            match &value.kind {
                ExprKind::TypeApply { .. } => return true,
                ExprKind::Call { callee, args } => {
                    if matches!(callee.kind, ExprKind::TypeApply { .. }) {
                        return true;
                    }
                    if !matches!(callee.kind, ExprKind::NamePath { .. }) {
                        pending.push(callee);
                    }
                    pending.extend(args);
                }
                ExprKind::NamePath { segments, .. } => {
                    if let [name] = segments.as_slice()
                        && let Some(index) = self.visible_binding_index(name)
                    {
                        if self.bindings[index].generic_scheme.is_some() {
                            return true;
                        }
                    } else if self
                        .environment
                        .function_path_for_value_in_owner(
                            segments,
                            self.function.module_name.as_deref(),
                            self.function.package_name.as_deref(),
                        )
                        .is_some_and(|function| !function.type_parameters.is_empty())
                    {
                        return true;
                    }
                }
                _ => value.for_each_child(&mut |child| pending.push(child)),
            }
        }
        false
    }

    // Capturing a private lexical query has a larger frame than testing a
    // provenance dependency. Allocate it only on the path that needs inference.
    #[inline(never)]
    fn query_expression_result_facts(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        retry_generic_arguments: bool,
    ) -> EffectExpressionResultFacts {
        let mut bindings = self.numeric_shape_bindings(expr, &mut Default::default());
        bindings.recovery_joins = self
            .divisor_admission
            .recovery_joins
            .get_or_init(Default::default)
            .clone();
        self.environment.expression_result_facts(
            expr,
            expected,
            self.function,
            &bindings,
            !self.defer_blocks.is_empty(),
            retry_generic_arguments,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_divisor_subtree_misses_do_not_hide_new_refusals() {
        let source = veln_source::SourceFile::new(
            "main.veln",
            "fn probe(x: Int) -> Int\n x % 0\n outer(inner(x / 0))\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let body = &module.functions[0].body;
        let BodyLineKind::Expr { expr: prefix } = &body[0].kind else {
            panic!("expected independent divisor expression");
        };
        let BodyLineKind::Expr { expr: outer } = &body[1].kind else {
            panic!("expected outer call");
        };
        let ExprKind::Call { args, .. } = &outer.kind else {
            panic!("expected outer call arguments");
        };
        let inner = &args[0];
        let ExprKind::Call { args, .. } = &inner.kind else {
            panic!("expected inner call arguments");
        };
        let divisor = &args[0];
        let mut checked = CheckedDivisorResults::default();
        checked.insert(prefix.node_id);
        assert!(!checked.subtree_contains_rejection(outer));
        assert!(checked.misses.borrow().contains_key(&inner.node_id));
        assert!(!checked.subtree_contains_rejection(inner));

        checked.insert(divisor.node_id);
        assert!(checked.subtree_contains_rejection(inner));
        assert!(checked.subtree_contains_rejection(outer));
    }

    #[test]
    fn saved_payload_body_facts_and_effects_share_argument_admission() {
        for selected in ["bad", "good"] {
            for callee in ["consume", "accept", "local_accept"] {
                let source = veln_source::SourceFile::new(
                    "main.veln",
                    format!(
                        "fn original<T, U, effect E>() -> Int effects [net]\n 42\nend\npub fn renamed = original\n\
                     type Callbacks\n Callbacks(bad: fn() -> Int effects [net], good: fn() -> Int effects [db])\nend\n\
                     fn clean() -> Int effects [db]\n 1\nend\nfn evaluate() -> () effects [fs]\n ()\nend\n\
                     fn consume<T, effect E>(callback: fn() -> T effects [...E]) -> () effects [time, ...E]\n ()\nend\npub fn accept = consume\n\
                     fn caller() -> ()\n let local_accept = ((accept))\n let value = Callbacks(begin\n evaluate()\n {{bad: renamed}}.bad\n end, clean)\n match value\n Callbacks(bad, good) => {callee}<Int>({selected})\n end\nend\n"
                    ),
                );
                let parsed = veln_syntax::parse(&source);
                assert!(parsed.diagnostics.is_empty());
                let module = veln_ast::lower_surface_ast(&parsed.tree);
                let env = TypeEnvironment::from_module(&module);
                let caller = module
                    .functions
                    .iter()
                    .find(|f| f.name.as_deref() == Some("caller"))
                    .unwrap();
                let mut interner = VariantDiagnosticInterner::default();
                let mut checker =
                    FunctionChecker::for_source_declaration(caller, &env, &mut interner);
                checker.check_body();
                assert_eq!(checker.diagnostics.len(), 1, "{:#?}", checker.diagnostics);
                assert_eq!(checker.diagnostics[0].id, "type.explicit_type_arguments");
                assert_eq!(
                    checker.checked_call_types.generic.len(),
                    usize::from(selected == "good")
                );
                assert!(checker.checked_call_types.row_calls.is_empty());
                let mut effects = checker
                    .inferred_effects
                    .iter()
                    .map(|e| e.effect.as_str())
                    .collect::<Vec<_>>();
                effects.sort();
                effects.dedup();
                assert_eq!(
                    effects,
                    if selected == "good" {
                        vec!["db", "fs", "time"]
                    } else {
                        vec!["fs"]
                    }
                );
            }
        }
    }

    fn saved_payload_invocation_source(selected: &str, derived: bool) -> veln_source::SourceFile {
        let invocation = if derived {
            format!("let result = {selected}()\n accept<Int>(result)")
        } else {
            format!("{selected}()")
        };
        veln_source::SourceFile::new(
            "main.veln",
            format!(
                "fn original<T, U, effect E>() -> Int effects [net]\n 42\nend\npub fn renamed = original\n\
         type Callbacks\n Callbacks(bad: fn() -> Int effects [net], good: fn() -> Int effects [db])\nend\n\
         fn clean() -> Int effects [db]\n 1\nend\nfn evaluate() -> () effects [fs]\n ()\nend\n\
         fn consume<T, effect E>(value: T) -> () effects [time]\n ()\nend\npub fn accept = consume\n\
         fn caller() -> ()\n let value = Callbacks(begin\n evaluate()\n {{bad: renamed}}.bad\n end, clean)\n match value\n Callbacks(bad, good) => begin\n {invocation}\n ()\n end\n end\nend\n"
            ),
        )
    }

    #[test]
    fn saved_payload_local_invocation_never_publishes_recovery_effects() {
        for selected in ["bad", "good"] {
            for derived in [false, true] {
                let source = saved_payload_invocation_source(selected, derived);
                let parsed = veln_syntax::parse(&source);
                assert!(parsed.diagnostics.is_empty());
                let module = veln_ast::lower_surface_ast(&parsed.tree);
                let env = TypeEnvironment::from_module(&module);
                let caller = module
                    .functions
                    .iter()
                    .find(|f| f.name.as_deref() == Some("caller"))
                    .unwrap();
                let mut interner = VariantDiagnosticInterner::default();
                let mut checker =
                    FunctionChecker::for_source_declaration(caller, &env, &mut interner);
                checker.check_body();
                assert_eq!(checker.diagnostics.len(), 1, "{:#?}", checker.diagnostics);
                assert_eq!(checker.diagnostics[0].id, "type.explicit_type_arguments");
                assert_eq!(
                    checker.checked_call_types.generic.len(),
                    usize::from(derived && selected == "good")
                );
                assert!(checker.checked_call_types.row_calls.is_empty());
                let mut effects = checker
                    .inferred_effects
                    .iter()
                    .map(|e| e.effect.as_str())
                    .collect::<Vec<_>>();
                effects.sort();
                effects.dedup();
                let mut expected = vec!["fs"];
                if selected == "good" {
                    expected.push("db");
                    if derived {
                        expected.push("time");
                    }
                }
                expected.sort();
                assert_eq!(effects, expected);
            }
        }
    }
}
