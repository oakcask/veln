use super::*;
use crate::types::EffectExpressionResultFacts;

#[derive(Default)]
pub(super) struct DivisorRefusals {
    operators: BTreeSet<NodeId>,
    calls: BTreeSet<NodeId>,
    // Refusal events are counted separately from diagnostics and from the set
    // of sites; a rechecked site is still a refusal in that argument query.
    pub(super) evaluations: usize,
}

impl DivisorRefusals {
    pub(super) fn record_operator(&mut self, node: NodeId) {
        self.evaluations += 1;
        self.operators.insert(node);
    }
}

impl FunctionChecker<'_> {
    // Keep result-fact and scratch-binding payloads off recursive call frames.
    #[inline(never)]
    pub(super) fn expression_value_is_rejected(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> bool {
        self.expression_has_negative_input(expr)
            && self
                .expression_result_facts(expr, expected, true)
                .rejects_value()
    }

    // A fully refused lexical value still has a diagnostic shape, but a
    // comparison against that shape would report a second failure. Partial
    // aggregate recovery does not erase independent shape checks.
    pub(super) fn expression_value_is_wholly_rejected(&self, expr: &Expr, expected: &Type) -> bool {
        self.call_refused_by_divisor(expr)
            || (self.expression_has_negative_input(expr)
                && self
                    .expression_result_facts(expr, Some(expected), true)
                    .rejects_whole_value())
    }

    fn call_refused_by_divisor(&self, expr: &Expr) -> bool {
        let node = match &expr.kind {
            ExprKind::Binary {
                op: BinaryOp::PipeGreater,
                right,
                ..
            } => right.node_id,
            _ => expr.node_id,
        };
        self.divisor_refusals.calls.contains(&node)
    }

    pub(super) fn retain_call_divisor_refusal(&mut self, expr: &Expr) {
        // A fixed result type still has no value to compare with the caller's
        // context after argument evaluation was refused.
        self.divisor_refusals.evaluations += 1;
        self.divisor_refusals.calls.insert(expr.node_id);
    }

    #[inline(never)]
    pub(super) fn lexical_argument_refusal(&self, expr: &Expr, expected: &Type) -> (bool, bool) {
        if !self.expression_has_negative_input(expr) {
            return (false, false);
        }
        let facts = self.expression_result_facts(expr, Some(expected), true);
        let divisor_refused = !self.module_initializer
            && (facts.divisor_statement_refused || facts.value_has_divisor_refusal());
        (facts.rejects_value() || divisor_refused, divisor_refused)
    }

    #[inline(never)]
    fn expression_has_negative_input(&self, expr: &Expr) -> bool {
        if !self.value_provenance_required {
            return false;
        }
        let mut pending = vec![expr];
        while let Some(value) = pending.pop() {
            if let ExprKind::NamePath { segments, .. } = &value.kind
                && let [name] = segments.as_slice()
                && let Some(index) = self.visible_binding_index(name)
                && EffectExpressionResultFacts::for_local(Type::Unknown, &self.bindings[index])
                    .rejects_value()
            {
                return true;
            }
            value.for_each_child(&mut |child| pending.push(child));
        }
        false
    }

    pub(super) fn expression_result_facts(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        failed_producer: bool,
    ) -> EffectExpressionResultFacts {
        if self.call_refused_by_divisor(expr) {
            return EffectExpressionResultFacts::refused_by_divisor();
        }
        // Admitted expressions without refused lexical inputs have no negative
        // paths to transport. Do not recheck a clean numeric/call tree merely
        // because an unrelated source prefix failed.
        if !self.expression_has_negative_input(expr)
            && (!failed_producer || !self.failed_producer_may_have_recovery(expr))
        {
            return EffectExpressionResultFacts::clean();
        }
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
        // Declaration signatures carry no selected result-path provenance.
        // Callee/instance errors are checked independently by infer_expr.
        if let ExprKind::Call { callee, args } = &expr.kind
            && args.is_empty()
            && let ExprKind::NamePath { segments, .. } = &callee.kind
            && !matches!(segments.as_slice(), [name] if self.visible_binding_index(name).is_some())
        {
            return EffectExpressionResultFacts::clean();
        }
        self.query_expression_result_facts(expr, expected)
    }

    // Ordinary constructor/type recovery cannot invent a scheme selection.
    // Query failed producers only when there is a possible scheme selection
    // or a checked zero divisor. The query tracks which result paths depend on
    // that failure; an independent field or tail is not itself a rejected value.
    #[inline(never)]
    fn failed_producer_may_have_recovery(&self, expr: &Expr) -> bool {
        let mut pending = vec![expr];
        while let Some(value) = pending.pop() {
            if self.divisor_refusals.operators.contains(&value.node_id) {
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
    ) -> EffectExpressionResultFacts {
        self.environment.expression_result_facts(
            expr,
            expected,
            self.function,
            &self.numeric_shape_bindings(expr, &mut Default::default()),
            !self.defer_blocks.is_empty(),
            self.retry_generic_arguments,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
