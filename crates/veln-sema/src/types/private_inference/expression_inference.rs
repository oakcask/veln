use super::*;
use crate::types::TypeParameterIdentityContext;

mod function_values;
use function_values::infer_private_signature_name_type;

#[allow(clippy::too_many_arguments)]
pub(crate) fn infer_private_signature_expr_type(
    expr: &Expr,
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &mut PrivateBindings,
    returns_by_path: &BTreeMap<FunctionKey, Type>,
    adts: &AdtRegistry,
) -> Type {
    let mut failures = 0;
    infer_private_signature_expr_type_with_failures(
        expr,
        expected,
        current_module,
        current_package,
        uses,
        bindings,
        None,
        returns_by_path,
        adts,
        &mut failures,
    )
    .ty
}

#[derive(Clone, Debug)]
pub(super) struct PrivateExprInference {
    pub(super) ty: Type,
    pub(super) may_contribute: bool,
    // Independent of recovery shape and constraint contribution. Failed probes
    // may supply useful bounds without proving an invocation was selected.
    pub(super) accepted: bool,
    // A named unannotated initializer can defer its own constructor ambiguity
    // until later same-scope uses complete its monotype. Discarded values cannot.
    pub(super) needs_constructor_context: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn infer_private_signature_expr_type_with_failures(
    expr: &Expr,
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &mut PrivateBindings,
    signatures_by_path: Option<&FunctionSignatureMap>,
    returns_by_path: &BTreeMap<FunctionKey, Type>,
    adts: &AdtRegistry,
    failures: &mut usize,
) -> PrivateExprInference {
    infer_private_signature_expr_type_with_expected_kind(
        expr,
        expected,
        current_module,
        current_package,
        uses,
        bindings,
        signatures_by_path,
        returns_by_path,
        adts,
        failures,
        None,
        false,
        true,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn infer_private_signature_expr_type_with_expected_kind(
    expr: &Expr,
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &mut PrivateBindings,
    signatures_by_path: Option<&FunctionSignatureMap>,
    returns_by_path: &BTreeMap<FunctionKey, Type>,
    adts: &AdtRegistry,
    failures: &mut usize,
    effect_declarations: Option<&EffectArgumentDeclarations<'_>>,
    expected_is_admitted: bool,
    retry_generic_arguments: bool,
    numeric_shape_only: bool,
) -> PrivateExprInference {
    let before = *failures;
    let mut context = PrivateSignatureInferContext {
        current_module,
        current_package,
        uses,
        type_parameters: None,
        bindings,
        signatures_by_path,
        returns_by_path,
        adts,
        failures,
        expected_is_admitted,
        retry_generic_arguments,
        independent_shapes: None,
        accepted: true,
        in_defer: effect_declarations.is_some_and(|declarations| declarations.in_defer),
        numeric_shape_only,
        effect_declarations,
    };
    let mut outcome = infer_private_expr_with_context(expr, expected, &mut context);
    outcome.accepted &=
        context.accepted && *context.failures == before && !outcome.needs_constructor_context;
    outcome
}

fn infer_private_expr_with_context(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    context.bindings.record_defer_reference(expr);
    if let Some(ty) = infer_private_leaf_type(expr) {
        return PrivateExprInference::successful(ty);
    }
    if let Some(ty) = infer_private_branch_type(expr, expected, context) {
        return PrivateExprInference::successful(ty);
    }
    if let Some(outcome) = infer_private_value_type(expr, expected, context) {
        return outcome;
    }
    if let Some(outcome) = infer_private_schema_type(expr, expected, context) {
        return outcome;
    }
    match &expr.kind {
        ExprKind::Prefix { op, expr } => PrivateExprInference::successful(
            infer_private_prefix_type(*op, expr, expected, context),
        ),
        ExprKind::Binary { op, left, right } => PrivateExprInference::successful(
            infer_private_binary_type(*op, left, right, expected, context),
        ),
        _ => unreachable!("delegated expressions return before operator inference"),
    }
}

impl PrivateExprInference {
    pub(super) fn rejected(ty: Type) -> Self {
        Self {
            ty,
            may_contribute: false,
            accepted: false,
            needs_constructor_context: false,
        }
    }

    pub(super) fn successful(ty: Type) -> Self {
        Self {
            ty,
            may_contribute: true,
            accepted: true,
            needs_constructor_context: false,
        }
    }
}

fn infer_private_leaf_type(expr: &Expr) -> Option<Type> {
    match &expr.kind {
        ExprKind::Missing | ExprKind::Hole { .. } | ExprKind::TypeApply { .. } => {
            Some(Type::Unknown)
        }
        ExprKind::StringLiteral(_) => Some(Type::string()),
        ExprKind::IntLiteral(_) => Some(Type::int()),
        ExprKind::FloatLiteral { .. } => Some(Type::float()),
        ExprKind::BoolLiteral(_) => Some(Type::bool()),
        ExprKind::Unit => Some(Type::unit()),
        _ => None,
    }
}

fn infer_private_branch_type(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
    match &expr.kind {
        ExprKind::Match { scrutinee, arms } => {
            Some(infer_private_match_type(scrutinee, arms, expected, context))
        }
        ExprKind::If {
            condition,
            then_branch,
            else_if_branches,
            else_branch,
        } => Some(infer_private_if_result_type(
            condition,
            then_branch,
            else_if_branches,
            else_branch,
            expected,
            context,
        )),
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
            Some(context.infer_body(body, expected))
        }
        _ => None,
    }
}

fn infer_private_value_type(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<PrivateExprInference> {
    match &expr.kind {
        ExprKind::NamePath { segments, .. } => Some(infer_private_signature_name_type(
            segments,
            expected,
            context.current_module,
            context.current_package,
            context.uses,
            context.bindings,
            context.signatures_by_path,
            context.adts,
            context
                .effect_declarations
                .map(|declarations| declarations.value_environment),
        )),
        ExprKind::List(items) => Some(infer_private_list_type(items, expected, context)),
        ExprKind::Dict(entries) => Some(infer_private_dict_type(entries, expected, context)),
        ExprKind::Record(fields) => Some(PrivateExprInference::successful(
            infer_private_record_type(fields, expected, context),
        )),
        ExprKind::Call { callee, args } => Some(PrivateExprInference::successful(
            infer_private_signature_call_type(callee, args, expected, context),
        )),
        ExprKind::Perform {
            effect,
            operation,
            args,
            ..
        } => Some(infer_private_effect_operation(
            effect, operation, args, context,
        )),
        ExprKind::Handle { body, entries } => {
            for entry in entries {
                if let Some(declarations) = context.effect_declarations {
                    let handler = crate::types::expression_effects::handler_for_path_in_owner(
                        &entry.handler,
                        context.uses,
                        context.current_module,
                        context.current_package,
                        declarations.handlers,
                        declarations.companion_access_targets,
                    );
                    infer_private_declared_arguments(
                        handler.map(|h| h.params.as_slice()),
                        &entry.args,
                        context,
                    );
                } else {
                    for arg in &entry.args {
                        context.infer(arg, None);
                    }
                }
            }
            Some(PrivateExprInference::successful(
                context.infer(body, expected),
            ))
        }
        _ => None,
    }
}

// Effect-call queries opt into the same owner/import/visibility resolution as
// the read-only argument query. Resolve declared operation types, never infer
// a perform result from the surrounding call's expected type.
fn infer_private_effect_operation(
    effect: &[String],
    operation: &str,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let Some(operations) = context.effect_declarations else {
        for arg in args {
            context.infer(arg, None);
        }
        return PrivateExprInference::successful(Type::Unknown);
    };
    let signature = crate::types::effect_inference::user_effect_signature_for_path(
        effect,
        context.uses,
        context.current_module,
        context.current_package,
        operations.effects,
        operations.companion_access_targets,
    )
    .and_then(|effect| {
        effect
            .operations
            .iter()
            .find(|candidate| candidate.name == operation)
    });
    let accepted =
        infer_private_declared_arguments(signature.map(|s| s.params.as_slice()), args, context);
    PrivateExprInference {
        ty: if accepted {
            signature.unwrap().return_type.clone()
        } else {
            Type::Unknown
        },
        may_contribute: accepted,
        accepted,
        needs_constructor_context: false,
    }
}

// Known operation and handler parameters share argument admission and the same
// journal. Rejected construction must not complete a neighboring monotype.
fn infer_private_declared_arguments(
    params: Option<&[Type]>,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> bool {
    context.bindings.begin_inference_transaction();
    let mut accepted = params.is_some_and(|params| params.len() == args.len());
    for (index, arg) in args.iter().enumerate() {
        let param = params.and_then(|params| params.get(index));
        let outcome = if let Some(param) = param {
            context.infer_expected_outcome(arg, param)
        } else {
            context.infer_outcome(arg, None)
        };
        accepted &= outcome.accepted && outcome.may_contribute && !outcome.ty.contains_unknown();
    }
    if accepted {
        context.bindings.commit_inference_transaction();
        true
    } else {
        context.bindings.rollback_inference_transaction();
        *context.failures += 1;
        context.accepted = false;
        false
    }
}

fn infer_private_prefix_type(
    op: veln_ast::PrefixOp,
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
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
            if expected.is_some_and(|expected| expected == &Type::float())
                || outcome.ty == Type::float()
            {
                Type::float()
            } else {
                Type::int()
            }
        }
        veln_ast::PrefixOp::BitwiseNot => Type::int(),
    };
    reject_private_operator_operand(&outcome, &operand_type, context);
    operand_type
}

pub(crate) fn infer_private_binary_type(
    op: veln_ast::BinaryOp,
    left: &Expr,
    right: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    if op == veln_ast::BinaryOp::PipeGreater {
        return infer_private_pipeline_type(left, right, expected, context);
    }

    context.accepted &= !(op == veln_ast::BinaryOp::Remainder
        && crate::operator_rules::is_literal_zero(right))
        && crate::operator_rules::invalid_literal_shift_count(op, right).is_none();
    let operand_context = private_binary_operand_context(op, left, right, expected, context);
    if let Some(operand) = operand_context {
        infer_private_contextual_binary(op, left, right, &operand, context)
    } else {
        infer_private_uncontextualized_binary(op, left, right, context)
    }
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
        veln_ast::BinaryOp::Equal | veln_ast::BinaryOp::NotEqual => Some(Type::Unknown),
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
) -> Type {
    for expr in [left, right] {
        let expected = crate::operator_rules::operand_expected_type(expr, Some(operand));
        let outcome = context.infer_outcome(expr, expected);
        reject_private_operator_operand(&outcome, operand, context);
    }
    private_binary_result_type(op, operand)
}

fn infer_private_uncontextualized_binary(
    op: veln_ast::BinaryOp,
    left: &Expr,
    right: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let left = context.infer_outcome(left, None);
    let right = context.infer_outcome(right, None);
    let operand = if left.ty == Type::float() || right.ty == Type::float() {
        Type::float()
    } else {
        Type::int()
    };
    reject_private_operator_operand(&left, &operand, context);
    reject_private_operator_operand(&right, &operand, context);
    private_binary_result_type(op, &operand)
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

fn infer_private_pipeline_type(
    left: &Expr,
    right: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let ExprKind::Call { callee, args } = &right.kind else {
        context.infer_outcome(left, None);
        context.infer_outcome(right, expected);
        *context.failures += 1;
        return Type::Unknown;
    };
    if !matches!(callee.kind, ExprKind::NamePath { .. }) {
        context.infer_outcome(left, None);
        context.infer_outcome(right, expected);
        *context.failures += 1;
        return Type::Unknown;
    }
    let mut piped_args = Vec::with_capacity(args.len() + 1);
    piped_args.push(left.clone());
    piped_args.extend(args.iter().cloned());
    infer_private_signature_call_type(callee, &piped_args, expected, context)
}

fn reject_private_operator_operand(
    outcome: &PrivateExprInference,
    expected: &Type,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    if outcome.may_contribute
        && !crate::operator_rules::permits_numeric_widening(expected, &outcome.ty)
        && !crate::type_relations::is_assignable_with_registry(expected, &outcome.ty, context.adts)
    {
        *context.failures += 1;
    }
}

pub(crate) fn item_type_unknown_as_none(ty: &Type) -> Option<&Type> {
    (ty != &Type::Unknown).then_some(ty)
}

pub(crate) struct PrivateSignatureInferContext<'a, 'f> {
    pub(crate) current_module: Option<&'a str>,
    pub(crate) current_package: Option<&'a str>,
    pub(crate) uses: &'a [UseDecl],
    pub(crate) type_parameters: Option<&'a TypeParameterIdentityContext<'a>>,
    pub(crate) bindings: &'a mut PrivateBindings,
    pub(crate) signatures_by_path: Option<&'a FunctionSignatureMap>,
    pub(crate) returns_by_path: &'a BTreeMap<FunctionKey, Type>,
    pub(crate) adts: &'a AdtRegistry,
    pub(crate) failures: &'f mut usize,
    pub(crate) expected_is_admitted: bool,
    pub(crate) retry_generic_arguments: bool,
    pub(super) independent_shapes: Option<IndependentArgumentShapes>,
    pub(crate) effect_declarations: Option<&'a EffectArgumentDeclarations<'a>>,
    pub(super) accepted: bool,
    pub(super) in_defer: bool,
    pub(super) numeric_shape_only: bool,
}

impl PrivateSignatureInferContext<'_, '_> {
    fn numeric_operand_context(
        &mut self,
        expected: Option<&Type>,
        operands: &[&Expr],
    ) -> Option<Type> {
        if self.numeric_shape_only {
            return None;
        }
        crate::operator_rules::numeric_operand_type(expected, operands, |expr| {
            // This query selects context only. No admission, completion, or
            // shape-cache evidence from it may escape into the real check.
            let failures = *self.failures;
            let accepted = self.accepted;
            let shapes = self.independent_shapes.take();
            self.numeric_shape_only = true;
            self.bindings.begin_inference_transaction();
            let outcome = self.infer_outcome(expr, None);
            self.bindings.rollback_inference_transaction();
            self.numeric_shape_only = false;
            self.independent_shapes = shapes;
            *self.failures = failures;
            self.accepted = accepted;
            Some(outcome.ty)
        })
    }

    pub(crate) fn projection_local_context(
        &self,
        name: &str,
    ) -> Option<crate::aggregate_type_join::LocalContext> {
        let current = &self
            .bindings
            .iter()
            .rev()
            .find(|binding| binding.name == name)?
            .ty;
        Some(
            if matches!(current, Type::Record(fields) if fields.is_empty()) {
                crate::aggregate_type_join::LocalContext::EmptyRecord
            } else if current.contains_unknown() {
                crate::aggregate_type_join::LocalContext::UnknownBearing
            } else {
                crate::aggregate_type_join::LocalContext::Complete
            },
        )
    }

    pub(crate) fn infer(&mut self, expr: &Expr, expected: Option<&Type>) -> Type {
        self.infer_outcome(expr, expected).ty
    }

    pub(super) fn infer_outcome(
        &mut self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> PrivateExprInference {
        self.infer_query(expr, expected, false, false)
    }

    pub(super) fn infer_unannotated_initializer_outcome(
        &mut self,
        expr: &Expr,
        single_binding: bool,
    ) -> PrivateExprInference {
        self.infer_query(
            expr,
            None,
            false,
            single_binding && matches!(expr.kind, ExprKind::NamePath { .. }),
        )
    }

    pub(super) fn infer_admitted_outcome(
        &mut self,
        expr: &Expr,
        expected: &Type,
    ) -> PrivateExprInference {
        self.infer_query(expr, Some(expected), true, false)
    }

    // Isolate per-expression acceptance and expected-context flags without
    // rebuilding the whole declaration environment on every recursive query.
    fn infer_query(
        &mut self,
        expr: &Expr,
        expected: Option<&Type>,
        admitted: bool,
        defer_constructor: bool,
    ) -> PrivateExprInference {
        let failure_count = *self.failures;
        let previous_admitted = std::mem::replace(&mut self.expected_is_admitted, admitted);
        let previous_accepted = std::mem::replace(&mut self.accepted, true);
        let previous_parameters = self.type_parameters.take();
        // Pending initializer admission is distinct from an ordinary query and
        // must never consume or publish an ordinary shape-cache result.
        let shape = (!defer_constructor)
            .then(|| independent_shapes::prepare(expr, expected, self))
            .flatten();
        let mut outcome = match shape.as_ref().and_then(|shape| shape.cached()) {
            Some(outcome) => outcome,
            None => infer_private_expr_with_context(expr, expected, self),
        };
        outcome.accepted &= self.accepted
            && *self.failures == failure_count
            && (defer_constructor || !outcome.needs_constructor_context);
        outcome.may_contribute &= *self.failures == failure_count;
        if *self.failures == failure_count
            && let Some(shape) = shape
        {
            shape.retain(self, &outcome);
        }
        self.type_parameters = previous_parameters;
        self.expected_is_admitted = previous_admitted;
        self.accepted = previous_accepted && outcome.accepted;
        outcome
    }

    pub(super) fn infer_expected_outcome(
        &mut self,
        expr: &Expr,
        expected: &Type,
    ) -> PrivateExprInference {
        let expected_is_admitted = self.expected_is_admitted;
        self.expected_is_admitted = false;
        let mut outcome = self.infer_outcome(expr, Some(expected));
        self.expected_is_admitted = expected_is_admitted;
        let rejected_here = outcome.ty != Type::Unknown
            && !crate::type_relations::is_assignable_with_registry(
                expected,
                &outcome.ty,
                self.adts,
            );
        if rejected_here && outcome.may_contribute {
            *self.failures += 1;
        }
        outcome.may_contribute &= !rejected_here;
        outcome.accepted &= !rejected_here;
        self.accepted &= outcome.accepted;
        outcome
    }

    pub(super) fn infer_nested_expected_outcome(
        &mut self,
        expr: &Expr,
        expected: &Type,
    ) -> PrivateExprInference {
        let expected_is_admitted = self.expected_is_admitted;
        self.expected_is_admitted = false;
        let mut outcome = self.infer_outcome(expr, Some(expected));
        self.expected_is_admitted = expected_is_admitted;
        let rejected_here = outcome.ty != Type::Unknown
            && !crate::type_relations::is_assignable_nested_with_registry(
                expected,
                &outcome.ty,
                self.adts,
            );
        if rejected_here && outcome.may_contribute {
            *self.failures += 1;
        }
        outcome.may_contribute &= !rejected_here;
        outcome.accepted &= !rejected_here;
        self.accepted &= outcome.accepted;
        outcome
    }

    pub(super) fn infer_body(&mut self, body: &[BodyLine], expected: Option<&Type>) -> Type {
        let binding_count = self.bindings.len();
        record_scoped_binding_count(self.bindings);
        let outcome = infer_private_body_lines(body, expected, self);
        self.bindings.truncate(binding_count);
        self.accepted &= outcome.accepted;
        outcome.ty
    }
}
