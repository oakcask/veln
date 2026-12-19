use super::*;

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
    let mut inputs = RequiredInputs::new(context);
    let outcome = context.infer_outcome(expr, operand_expected);
    let operand_type = match op {
        veln_ast::PrefixOp::Not => Type::bool(),
        veln_ast::PrefixOp::Negate => {
            if outcome.awaiting_private_return
                && outcome.ty == Type::Unknown
                && !context.numeric_shape_only
            {
                operand_context.unwrap_or(Type::Unknown)
            } else if outcome.ty == Type::float() {
                Type::float()
            } else {
                Type::int()
            }
        }
        veln_ast::PrefixOp::BitwiseNot => Type::int(),
    };
    inputs.observe(&outcome);
    reject_private_operator_operand(&outcome, &operand_type, context);
    inputs.finish(
        PrivateExprInference::successful(operand_type),
        ValueRefusal::None,
        context,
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
        let mut inputs = RequiredInputs::new(context);
        let left = context.infer_outcome(first, None);
        let expected = private_nullary_equality_candidate(peer, context)
            .then_some(&left.ty)
            .filter(|ty| !ty.contains_unknown());
        let right = context.infer_outcome(peer, expected);
        inputs.observe(&left);
        inputs.observe(&right);
        if private_operator_operand_has_evidence(&left)
            && private_operator_operand_has_evidence(&right)
            && !crate::type_relations::equality_operands_compatible(
                &left.ty,
                &right.ty,
                context.adts,
            )
        {
            *context.failures += 1;
        }
        return inputs.finish(
            PrivateExprInference::successful(Type::bool()),
            ValueRefusal::None,
            context,
        );
    }

    context.accepted &= crate::operator_rules::invalid_literal_shift_count(op, right).is_none()
        && !(context.bindings.is_module_value_initializer
            && crate::operator_rules::is_literal_zero_remainder(op, right));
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
    let mut inputs = RequiredInputs::new(context);
    let mut divisor = PrivateDivisorAdmission::NotRefused;
    for (index, expr) in [left, right].into_iter().enumerate() {
        let expected = crate::operator_rules::operand_expected_type(expr, Some(operand));
        let outcome = context.infer_outcome(expr, expected);
        reject_private_operator_operand(&outcome, operand, context);
        if index == 0 {
            divisor = private_divisor_admission(op, operand, &outcome, right, context);
        }
        inputs.observe(&outcome);
    }
    finish_private_binary(op, operand, divisor, inputs, context)
}

fn infer_private_uncontextualized_binary(
    op: veln_ast::BinaryOp,
    left: &Expr,
    right: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let mut inputs = RequiredInputs::new(context);
    let lhs = context.infer_outcome(left, None);
    let rhs = context.infer_outcome(right, None);
    let operand = if lhs.ty == Type::float() || rhs.ty == Type::float() {
        Type::float()
    } else {
        Type::int()
    };
    reject_private_operator_operand(&lhs, &operand, context);
    reject_private_operator_operand(&rhs, &operand, context);
    inputs.observe(&lhs);
    inputs.observe(&rhs);
    let divisor = private_divisor_admission(op, &operand, &lhs, right, context);
    finish_private_binary(op, &operand, divisor, inputs, context)
}

fn finish_private_binary(
    op: veln_ast::BinaryOp,
    operand: &Type,
    divisor: PrivateDivisorAdmission,
    inputs: RequiredInputs,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    if matches!(divisor, PrivateDivisorAdmission::AwaitingDividend) {
        // Int mode alone doesn't settle this operator. Preserve a recursive
        // wait so an independent seed can reach rechecking, but do not let
        // this operation supply a result type or certify evaluation.
        let mut result = inputs.finish(
            PrivateExprInference::successful(Type::Unknown),
            ValueRefusal::None,
            context,
        );
        result.accepted = false;
        result.may_contribute = false;
        return result;
    }
    let refusal = match divisor {
        PrivateDivisorAdmission::Refused => ValueRefusal::ZeroDivisor,
        _ => ValueRefusal::None,
    };
    inputs.finish(
        PrivateExprInference::successful(private_binary_result_type(op, operand)),
        refusal,
        context,
    )
}

enum PrivateDivisorAdmission {
    NotRefused,
    AwaitingDividend,
    Refused,
}

fn private_divisor_admission(
    op: veln_ast::BinaryOp,
    operand: &Type,
    dividend: &PrivateExprInference,
    right: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateDivisorAdmission {
    if !context.bindings.is_module_value_initializer
        && *operand == Type::int()
        && (dividend.ty == Type::int() || dividend.ty == Type::Unknown)
        && context
            .numeric_shapes
            .constant_integers
            .is_zero_divisor(op, right)
    {
        if dividend.ty == Type::Unknown && dividend.awaiting_private_return {
            if !context.numeric_shape_only
                && let Some(reads) = context
                    .signatures_by_path
                    .and_then(|map| map.body_return_reads.as_ref())
            {
                reads.wait_for_dividend();
            }
            PrivateDivisorAdmission::AwaitingDividend
        } else {
            // Without a return wait, block signature contributions from a
            // provisional Int shape as well. This is not diagnostic evidence.
            PrivateDivisorAdmission::Refused
        }
    } else {
        PrivateDivisorAdmission::NotRefused
    }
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

fn reject_private_operator_operand(
    outcome: &PrivateExprInference,
    expected: &Type,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    if private_operator_operand_has_evidence(outcome)
        && !crate::type_relations::is_assignable_with_registry(expected, &outcome.ty, context.adts)
    {
        *context.failures += 1;
    }
}

fn private_operator_operand_has_evidence(outcome: &PrivateExprInference) -> bool {
    outcome.argument_refusal() == ValueRefusal::None
        && (outcome.may_contribute || outcome.awaiting_private_return)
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
            effect_declarations: self.effect_declarations,
            accepted: true,
            divisor_refused: false,
            in_defer: self.in_defer,
            numeric_shape_only: true,
            concurrency_shapes: Default::default(),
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
            Some(self.numeric_operand_shape(expr, ordered))
        })
    }

    fn numeric_operand_shape(&mut self, expr: &Expr, ordered: bool) -> Type {
        if ordered
            && let Some(ty) = self
                .numeric_shapes
                .lexical
                .shape_in_source_order(expr, |leaf| self.numeric_leaf_shape(leaf, false))
        {
            return ty;
        }
        self.fixed_numeric_operand_type(expr)
            .or_else(|| {
                self.numeric_shapes
                    .lexical
                    .shape_with_stable_leaves(expr, |leaf| self.stable_numeric_leaf_shape(leaf))
            })
            .or_else(|| {
                self.numeric_shapes
                    .syntax
                    .shape(expr, self.current_module, self.current_package)
            })
            .unwrap_or_else(|| self.probe_numeric_operand_shape(expr))
    }

    // The fallback needs lexical inference, but only its result shape is
    // cached for the referenced lexical inputs. Real checking still visits
    // the operand again; a probe cannot admit it or publish type completion.
    fn probe_numeric_operand_shape(&mut self, expr: &Expr) -> Type {
        #[cfg(test)]
        crate::operator_rules::record_numeric_shape_work();
        let query = independent_shapes::prepare_numeric(expr, self);
        if let Some(ty) = query.cached() {
            return ty;
        }
        let failures = *self.failures;
        let accepted = self.accepted;
        let divisor_refused = self.divisor_refused;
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
        self.divisor_refused = divisor_refused;
        query.retain(expr, self, &outcome.ty);
        outcome.ty
    }
}
