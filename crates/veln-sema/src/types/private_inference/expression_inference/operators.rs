use super::*;
use crate::semantic_model::ResultRecovery;

pub(super) fn infer_private_prefix_outcome(
    op: veln_ast::PrefixOp,
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let operand_context = match op {
        veln_ast::PrefixOp::Not => Some(Type::bool()),
        veln_ast::PrefixOp::BitwiseNot => Some(Type::int()),
        veln_ast::PrefixOp::Negate => context.numeric_operand_context(expected, &[expr]),
    };
    let operand_expected =
        crate::operator_rules::operand_expected_type(expr, operand_context.as_ref());
    let outcome = context.infer_outcome(expr, operand_expected);
    let operand_type = match op {
        veln_ast::PrefixOp::Not => Type::bool(),
        veln_ast::PrefixOp::Negate => {
            if outcome.ty == Type::float() {
                Type::float()
            } else {
                Type::int()
            }
        }
        veln_ast::PrefixOp::BitwiseNot => Type::int(),
    };
    let established = check_private_operator_operand(&outcome, &operand_type, context);
    private_scalar_operator_outcome(
        operand_type,
        outcome.has_rejected_value(),
        outcome.value_has_divisor_refusal(),
        established,
    )
}

pub(super) fn infer_private_binary_outcome(
    op: veln_ast::BinaryOp,
    left: &Expr,
    right: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    if matches!(op, veln_ast::BinaryOp::Equal | veln_ast::BinaryOp::NotEqual) {
        let (first, peer) = if private_nullary_equality_candidate(left, context) {
            (right, left)
        } else {
            (left, right)
        };
        let left = context.infer_outcome(first, None);
        let expected = private_nullary_equality_candidate(peer, context)
            .then_some(&left.ty)
            .filter(|ty| !ty.contains_unknown());
        let right = context.infer_outcome(peer, expected);
        if left.may_contribute
            && right.may_contribute
            && !crate::type_relations::equality_operands_compatible(
                &left.ty,
                &right.ty,
                context.adts,
            )
        {
            *context.failures += 1;
        }
        // Equality always produces Bool, so it cannot establish an Int
        // operand type for the constant divisor rule.
        return PrivateExprInference::successful(Type::bool()).with_required_input_refusal(
            left.required_input_refusal()
                .union(&right.required_input_refusal()),
        );
    }

    context.accepted &= crate::operator_rules::invalid_literal_shift_count(op, right).is_none();
    let operand_context = private_binary_operand_context(op, left, right, expected, context);
    if let Some(operand) = operand_context {
        infer_private_contextual_binary(op, left, right, &operand, context)
    } else {
        infer_private_uncontextualized_binary(op, left, right, context)
    }
}

fn private_nullary_equality_candidate(
    expr: &Expr,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> bool {
    let ExprKind::NamePath { segments, .. } = &expr.kind else {
        return false;
    };
    if let [name] = segments.as_slice()
        && context.bindings.visible_index(name).is_some()
    {
        return false;
    }
    super::function_values::private_nullary_constructor(
        segments,
        None,
        context.current_module,
        context.current_package,
        context.uses,
        context.adts,
    )
    .is_some_and(|ctor| !ctor.descriptor.type_parameters.is_empty())
}

fn private_binary_operand_context(
    op: veln_ast::BinaryOp,
    left: &Expr,
    right: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
    match op {
        veln_ast::BinaryOp::Add
        | veln_ast::BinaryOp::Subtract
        | veln_ast::BinaryOp::Multiply
        | veln_ast::BinaryOp::Divide => context.numeric_operand_context(expected, &[left, right]),
        veln_ast::BinaryOp::Less
        | veln_ast::BinaryOp::LessEqual
        | veln_ast::BinaryOp::Greater
        | veln_ast::BinaryOp::GreaterEqual => context.numeric_operand_context(None, &[left, right]),
        veln_ast::BinaryOp::Or | veln_ast::BinaryOp::And => Some(Type::bool()),
        _ => Some(Type::int()),
    }
}

// Keep the recursive operand frame separate from mode selection and fallback
// result construction. Deep generic/operator trees need only one outcome live.
fn infer_private_contextual_binary(
    op: veln_ast::BinaryOp,
    left: &Expr,
    right: &Expr,
    operand: &Type,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let mut established = true;
    let mut rejected_value = false;
    let mut divisor_refused = false;
    let can_refuse =
        *operand == Type::int() && crate::operator_rules::divisor_operator_text(op).is_some();
    let mut pending_operand = false;
    for expr in [left, right] {
        let expected = crate::operator_rules::operand_expected_type(expr, Some(operand));
        let outcome = context.infer_outcome(expr, expected);
        established &= check_private_operator_operand(&outcome, operand, context);
        rejected_value |= outcome.has_rejected_value();
        divisor_refused |= outcome.value_has_divisor_refusal();
        pending_operand |= can_refuse && unresolved_divisor_operand(&outcome);
    }
    divisor_refused |=
        can_refuse && divisor_blocks_value(op, right, established, pending_operand, context);
    private_scalar_operator_outcome(
        private_binary_result_type(op, operand),
        rejected_value,
        divisor_refused,
        established,
    )
}

fn infer_private_uncontextualized_binary(
    op: veln_ast::BinaryOp,
    left: &Expr,
    right: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let lhs = context.infer_outcome(left, None);
    let rhs = context.infer_outcome(right, None);
    let operand = if lhs.ty == Type::float() || rhs.ty == Type::float() {
        Type::float()
    } else {
        Type::int()
    };
    let established = check_private_operator_operand(&lhs, &operand, context)
        & check_private_operator_operand(&rhs, &operand, context);
    let zero_divisor = operand == Type::int()
        && divisor_blocks_value(
            op,
            right,
            established,
            unresolved_divisor_operand(&lhs),
            context,
        );
    private_scalar_operator_outcome(
        private_binary_result_type(op, &operand),
        lhs.has_rejected_value() || rhs.has_rejected_value(),
        zero_divisor || lhs.value_has_divisor_refusal() || rhs.value_has_divisor_refusal(),
        established,
    )
}

fn unresolved_divisor_operand(outcome: &PrivateExprInference) -> bool {
    outcome.accepted && outcome.may_contribute && outcome.ty.contains_unknown()
}

fn divisor_blocks_value(
    op: veln_ast::BinaryOp,
    right: &Expr,
    established: bool,
    pending_operand: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> bool {
    if !(established || pending_operand)
        || !context
            .numeric_shapes
            .constant_integers
            .is_zero_divisor(op, right)
    {
        return false;
    }
    if established {
        context.divisor_refusals.operations += 1;
    } else {
        // This is not a diagnostic or established type evidence. Withhold
        // the value (including a later binding read) until an independent
        // constraint decides the operand type on a subsequent inference pass.
        context.divisor_refusals.pending_operands += 1;
    }
    true
}

fn private_scalar_operator_outcome(
    ty: Type,
    rejected_value: bool,
    divisor_refused: bool,
    established: bool,
) -> PrivateExprInference {
    let mut outcome =
        PrivateExprInference::successful(ty).with_required_input_refusal(if divisor_refused {
            ResultRecovery::divisor()
        } else {
            ResultRecovery::whole(rejected_value)
        });
    outcome.operator_type_evidence = Some(established);
    outcome
}

fn private_binary_result_type(op: veln_ast::BinaryOp, operand: &Type) -> Type {
    match op {
        veln_ast::BinaryOp::Equal
        | veln_ast::BinaryOp::NotEqual
        | veln_ast::BinaryOp::Less
        | veln_ast::BinaryOp::LessEqual
        | veln_ast::BinaryOp::Greater
        | veln_ast::BinaryOp::GreaterEqual
        | veln_ast::BinaryOp::Or
        | veln_ast::BinaryOp::And => Type::bool(),
        _ => operand.clone(),
    }
}

pub(super) fn infer_private_pipeline_outcome(
    left: &Expr,
    right: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let ExprKind::Call { callee, args } = &right.kind else {
        context.infer_outcome(left, None);
        context.infer_outcome(right, expected);
        *context.failures += 1;
        return PrivateExprInference::rejected(Type::Unknown);
    };
    if !matches!(callee.kind, ExprKind::NamePath { .. }) {
        context.infer_outcome(left, None);
        context.infer_outcome(right, expected);
        *context.failures += 1;
        return PrivateExprInference::rejected(Type::Unknown);
    }
    let mut piped_args = Vec::with_capacity(args.len() + 1);
    piped_args.push(left.clone());
    piped_args.extend(args.iter().cloned());
    infer_private_signature_call_outcome(callee, &piped_args, expected, context)
}

fn operator_type_is_established(outcome: &PrivateExprInference) -> bool {
    !outcome.ty.contains_unknown()
        && outcome
            .operator_type_evidence
            .unwrap_or(outcome.may_contribute)
}

fn check_private_operator_operand(
    outcome: &PrivateExprInference,
    expected: &Type,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> bool {
    let compatible =
        crate::type_relations::is_assignable_with_registry(expected, &outcome.ty, context.adts);
    if outcome.may_contribute && !compatible {
        *context.failures += 1;
    }
    compatible && operator_type_is_established(outcome)
}

impl PrivateSignatureInferContext<'_, '_> {
    pub(super) fn stable_numeric_leaf_shape(&self, expr: &Expr) -> Option<Type> {
        if (self.in_defer || self.bindings.defer_capture_boundary().is_some())
            && !crate::operator_rules::capture_independent_numeric_leaf(expr, |name| {
                self.bindings.visible_index(name).is_some()
            })
        {
            return None;
        }
        if let ExprKind::NamePath { segments, .. } = &expr.kind
            && let [name] = segments.as_slice()
            && let Some(index) = self.bindings.visible_index(name)
        {
            return call_inference::private_fixed_numeric_type(&self.bindings[index].ty);
        }
        self.fixed_numeric_operand_type(expr)
            .or_else(|| self.numeric_leaf_shape(expr, true))
    }

    fn numeric_leaf_shape(&self, expr: &Expr, detached: bool) -> Option<Type> {
        // Independent precomputation must not advance first-defer-capture positions, even
        // when a type transaction would roll back. Use the same scoped facts
        // and owner as ordinary inference, but a disposable binding snapshot.
        let mut bindings = referenced_private_bindings(expr, self.bindings);
        if detached {
            bindings.detach_numeric_shape_captures();
        }
        let mut failures = 0;
        let mut query = PrivateSignatureInferContext {
            current_module: self.current_module,
            current_package: self.current_package,
            uses: self.uses,
            type_parameters: self.type_parameters,
            bindings: &mut bindings,
            signatures_by_path: self.signatures_by_path,
            returns_by_path: self.returns_by_path,
            adts: self.adts,
            failures: &mut failures,
            expected_is_admitted: false,
            retry_generic_arguments: self.retry_generic_arguments,
            independent_shapes: Some(Default::default()),
            numeric_shapes: Default::default(),
            divisor_refusals: Default::default(),
            effect_declarations: self.effect_declarations,
            accepted: true,
            in_defer: self.in_defer,
            numeric_shape_only: true,
            infer_http2_worker: false,
        };
        Some(query.infer_outcome(expr, None).ty)
    }

    // Conclusive result shapes do not need argument or prefix exploration.
    // Non-immediate operands fall through to the shared lexical query below.
    fn fixed_numeric_operand_type(&self, expr: &Expr) -> Option<Type> {
        match &expr.kind {
            ExprKind::Call { callee, .. } => {
                call_inference::private_fixed_numeric_call_result(callee, self)
            }
            ExprKind::NamePath { segments, .. } => {
                if let [name] = segments.as_slice()
                    && let Some(index) = self.bindings.visible_index(name)
                {
                    return call_inference::private_fixed_numeric_type(&self.bindings[index].ty);
                }
                let environment = self.effect_declarations?.value_environment;
                let crate::types::ModuleValueLookup::Available(value) = environment
                    .module_value_path_in_owner(
                        segments,
                        self.current_module,
                        self.current_package,
                    )
                else {
                    return None;
                };
                call_inference::private_fixed_numeric_type(value.ty())
            }
            _ => infer_private_leaf_type(expr),
        }
    }

    fn numeric_operand_context(
        &mut self,
        expected: Option<&Type>,
        operands: &[&Expr],
    ) -> Option<Type> {
        let ordered = self
            .numeric_shapes
            .lexical
            .needs_ordered_discovery(operands);
        // Mode probes roll back type writes. Outside source-order/capture
        // regions, ask the smaller operand first so a conclusive Float shape
        // does not repeatedly reopen a growing generic peer. Real operand
        // admission below remains in source order.
        let may_reorder =
            !ordered && !self.in_defer && self.bindings.defer_capture_boundary().is_none();
        if may_reorder
            && let Some(ty) = crate::operator_rules::structured_float_peer(operands, |expr| {
                self.numeric_shapes
                    .syntax
                    .shape(expr, self.current_module, self.current_package)
            })
        {
            return Some(ty);
        }
        let pair;
        let operands = if let [left, right] = operands {
            pair = crate::operator_rules::numeric_query_order(left, right, may_reorder);
            pair.as_slice()
        } else {
            operands
        };
        crate::operator_rules::numeric_operand_type(expected, operands, |expr| {
            if ordered
                && let Some(ty) = self
                    .numeric_shapes
                    .lexical
                    .shape_in_source_order(expr, |leaf| self.numeric_leaf_shape(leaf, false))
            {
                return Some(ty);
            }
            // Every structural operand uses lexical inference, including its
            // source-order prefix admission. Memoize only this disposable
            // query's result shape, keyed by the referenced lexical inputs.
            // Re-entering an operand with Float context still performs a real
            // admission/completion check; it never consumes this shape cache.
            if let Some(ty) = self.fixed_numeric_operand_type(expr) {
                return Some(ty);
            }
            if let Some(ty) = self
                .numeric_shapes
                .lexical
                .shape_with_stable_leaves(expr, |leaf| self.stable_numeric_leaf_shape(leaf))
            {
                return Some(ty);
            }
            if let Some(ty) =
                self.numeric_shapes
                    .syntax
                    .shape(expr, self.current_module, self.current_package)
            {
                return Some(ty);
            }
            self.probe_numeric_operand_type(expr)
        })
    }

    fn probe_numeric_operand_type(&mut self, expr: &Expr) -> Option<Type> {
        #[cfg(test)]
        crate::operator_rules::record_numeric_shape_work();
        let query = independent_shapes::prepare_numeric(expr, self);
        if let Some(ty) = query.cached() {
            return Some(ty);
        }
        let failures = *self.failures;
        let accepted = self.accepted;
        let divisor_refusals = self.divisor_refusals;
        let shapes =
            (!self.numeric_shape_only).then(|| self.independent_shapes.replace(Default::default()));
        let numeric_shape_only = std::mem::replace(&mut self.numeric_shape_only, true);
        self.bindings.begin_inference_transaction();
        let outcome = self.infer_outcome(expr, None);
        self.bindings.rollback_inference_transaction();
        self.numeric_shape_only = numeric_shape_only;
        if let Some(shapes) = shapes {
            self.independent_shapes = shapes;
        }
        *self.failures = failures;
        self.accepted = accepted;
        self.divisor_refusals = divisor_refusals;
        query.retain(expr, self, &outcome.ty);
        Some(outcome.ty)
    }
}
