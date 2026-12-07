use super::*;
use crate::types::TypeParameterIdentityContext;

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

pub(crate) struct CheckedEffectArgumentTypes {
    signatures: FunctionSignatureMap,
    returns: FunctionReturnMap,
}

impl CheckedEffectArgumentTypes {
    pub(crate) fn new(
        functions: &[FunctionSignature],
        explicit_calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) -> Self {
        #[cfg(test)]
        crate::types::effect_inference_counters::record_argument_signature_copies(functions.len());
        Self {
            signatures: signatures_by_path(functions, explicit_calls),
            returns: returns_by_path(functions),
        }
    }

    pub(crate) fn update_effects(&mut self, key: &FunctionKey, effects: &[String]) {
        if let Some(signature) = self.signatures.get_mut(key) {
            signature.effects = effects.to_vec();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn infer_checked_effect_argument_type(
    expr: &Expr,
    expected: &Type,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &[Binding],
    argument_types: &CheckedEffectArgumentTypes,
    adts: &AdtRegistry,
    retry_generic_arguments: bool,
) -> Option<crate::call_resolution::generic::InstanceArgument> {
    let mut bindings = referenced_private_bindings(expr, bindings);
    let mut failures = 0;
    let outcome = infer_private_signature_expr_type_with_expected_kind(
        expr,
        Some(expected),
        current_module,
        current_package,
        uses,
        &mut bindings,
        Some(&argument_types.signatures),
        &argument_types.returns,
        adts,
        &mut failures,
        false,
        retry_generic_arguments,
    );
    (failures == 0 && outcome.may_contribute && outcome.ty != Type::Unknown).then_some(
        crate::call_resolution::generic::InstanceArgument {
            ty: outcome.ty,
            accepted: outcome.accepted,
        },
    )
}

// Advance the lexical monotypes after one evaluated expression. Reuse the
// private checker's scoped inference and journal, without copying the binding
// environment. Recovery shapes and failed callback selections cannot commit
// completion for a subsequent effect query.
#[allow(clippy::too_many_arguments)]
pub(crate) fn complete_effect_expression_bindings(
    expr: &Expr,
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &mut PrivateBindings,
    argument_types: &std::cell::OnceCell<CheckedEffectArgumentTypes>,
    functions: &[FunctionSignature],
    explicit_calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    adts: &AdtRegistry,
    validate_completed: bool,
) -> bool {
    // The region visitor already checked these statements in source order.
    // An enclosing call validates their escaping constraints transactionally;
    // replaying each enclosing block here would repeatedly scan nested bodies.
    if matches!(
        expr.kind,
        ExprKind::Begin { .. } | ExprKind::BranchBody { .. }
    ) {
        return true;
    }
    fn needs_completion(expr: &Expr, bindings: &PrivateBindings) -> bool {
        if matches!(
            expr.kind,
            ExprKind::Begin { .. } | ExprKind::BranchBody { .. }
        ) {
            return false;
        }
        if let Some(index) = bindings.transparent_local_index(expr) {
            let binding = &bindings[index];
            return binding.generic_scheme.is_none() && binding.ty.contains_unknown();
        }
        let mut found = false;
        expr.for_each_child(&mut |child| {
            if !found {
                found = needs_completion(child, bindings);
            }
        });
        found
    }
    // The usual complete-local path needs neither captures nor signature maps.
    if !validate_completed && !needs_completion(expr, bindings) {
        return true;
    }
    bindings.begin_inference_transaction();
    let argument_types =
        argument_types.get_or_init(|| CheckedEffectArgumentTypes::new(functions, explicit_calls));
    let mut failures = 0;
    let outcome = infer_private_signature_expr_type_with_expected_kind(
        expr,
        expected,
        current_module,
        current_package,
        uses,
        bindings,
        Some(&argument_types.signatures),
        &argument_types.returns,
        adts,
        &mut failures,
        false,
        true,
    );
    if failures == 0
        && outcome.accepted
        && outcome.may_contribute
        && expected.is_none_or(|expected| {
            crate::type_relations::is_assignable_nested_with_registry(expected, &outcome.ty, adts)
        })
    {
        bindings.commit_inference_transaction();
        true
    } else {
        bindings.rollback_inference_transaction();
        false
    }
}

#[derive(Clone, Debug)]
pub(super) struct PrivateExprInference {
    pub(super) ty: Type,
    pub(super) may_contribute: bool,
    // Independent of recovery shape and constraint contribution. Failed probes
    // may supply useful bounds without proving an invocation was selected.
    pub(super) accepted: bool,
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
        false,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn infer_private_signature_expr_type_with_expected_kind(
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
    expected_is_admitted: bool,
    retry_generic_arguments: bool,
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
        accepted: true,
    };
    let mut outcome = infer_private_expr_with_context(expr, expected, &mut context);
    outcome.accepted &= context.accepted && *context.failures == before;
    outcome
}

fn infer_private_expr_with_context(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    if let Some(ty) = infer_private_leaf_type(expr) {
        return PrivateExprInference::successful(ty);
    }
    if let Some(ty) = infer_private_branch_type(expr, expected, context) {
        return PrivateExprInference::successful(ty);
    }
    if let Some(outcome) = infer_private_value_type(expr, expected, context) {
        return outcome;
    }
    if let Some(ty) = infer_private_schema_type(expr, expected, context) {
        return PrivateExprInference::successful(ty);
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
    pub(super) fn successful(ty: Type) -> Self {
        Self {
            ty,
            may_contribute: true,
            accepted: true,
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
        ExprKind::NamePath { segments, .. } => Some(PrivateExprInference::successful(
            infer_private_signature_name_type(
                segments,
                expected,
                context.current_module,
                context.current_package,
                context.uses,
                context.bindings,
                context.signatures_by_path,
                context.adts,
            ),
        )),
        ExprKind::List(items) => Some(infer_private_list_type(items, expected, context)),
        ExprKind::Dict(entries) => Some(infer_private_dict_type(entries, expected, context)),
        ExprKind::Record(fields) => Some(PrivateExprInference::successful(
            infer_private_record_type(fields, expected, context),
        )),
        ExprKind::Call { callee, args } => Some(PrivateExprInference::successful(
            infer_private_signature_call_type(callee, args, expected, context),
        )),
        ExprKind::Perform { args, .. } => {
            for arg in args {
                context.infer(arg, None);
            }
            Some(PrivateExprInference::successful(Type::Unknown))
        }
        ExprKind::Handle { body, entries } => {
            for entry in entries {
                for arg in &entry.args {
                    context.infer(arg, None);
                }
            }
            Some(PrivateExprInference::successful(
                context.infer(body, expected),
            ))
        }
        _ => None,
    }
}

fn infer_private_schema_type(
    expr: &Expr,
    _expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
    match &expr.kind {
        ExprKind::SchemaDecode { input, base, .. } => {
            context.infer(input, Some(&Type::named("ByteView", Vec::new())));
            context.infer(base, Some(&Type::named("ByteOffset", Vec::new())));
            Some(Type::Unknown)
        }
        ExprKind::SchemaEncode { value, .. } => {
            context.infer(value, None);
            Some(Type::Unknown)
        }
        ExprKind::SchemaValidate { value, base, .. } => {
            context.infer(value, None);
            context.infer(base, Some(&Type::named("ByteOffset", Vec::new())));
            Some(Type::Unknown)
        }
        ExprKind::FieldAccess { base, field, .. } => Some(
            context
                .infer(base, None)
                .record_field(field)
                .cloned()
                .unwrap_or(Type::Unknown),
        ),
        ExprKind::Try { expr: inner, .. } => Some({
            let inner_type = context.infer(inner, None);
            adt::result_parts(&inner_type).map_or(Type::Unknown, |(value, _)| value.clone())
        }),
        _ => None,
    }
}

fn infer_private_prefix_type(
    op: veln_ast::PrefixOp,
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let outcome = context.infer_outcome(expr, None);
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

    let left = context.infer_outcome(left, None);
    let right = context.infer_outcome(right, None);
    let numeric_type = if expected.is_some_and(|expected| expected == &Type::float())
        || left.ty == Type::float()
        || right.ty == Type::float()
    {
        Type::float()
    } else {
        Type::int()
    };
    let (operand_type, result_type) = match op {
        veln_ast::BinaryOp::Equal | veln_ast::BinaryOp::NotEqual => (Type::Unknown, Type::bool()),
        veln_ast::BinaryOp::Less
        | veln_ast::BinaryOp::LessEqual
        | veln_ast::BinaryOp::Greater
        | veln_ast::BinaryOp::GreaterEqual => (numeric_type, Type::bool()),
        veln_ast::BinaryOp::Or | veln_ast::BinaryOp::And => (Type::bool(), Type::bool()),
        veln_ast::BinaryOp::BitwiseOr
        | veln_ast::BinaryOp::BitwiseXor
        | veln_ast::BinaryOp::BitwiseAnd
        | veln_ast::BinaryOp::ShiftLeft
        | veln_ast::BinaryOp::ShiftRight
        | veln_ast::BinaryOp::ShiftRightLogical => (Type::int(), Type::int()),
        veln_ast::BinaryOp::Add
        | veln_ast::BinaryOp::Subtract
        | veln_ast::BinaryOp::Multiply
        | veln_ast::BinaryOp::Divide => (numeric_type.clone(), numeric_type),
        veln_ast::BinaryOp::Remainder => (Type::int(), Type::int()),
        veln_ast::BinaryOp::PipeGreater => unreachable!("pipeline returned before operand checks"),
    };
    reject_private_operator_operand(&left, &operand_type, context);
    reject_private_operator_operand(&right, &operand_type, context);
    result_type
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
        && !crate::type_relations::is_assignable_with_registry(expected, &outcome.ty, context.adts)
    {
        *context.failures += 1;
    }
}

pub(crate) fn item_type_unknown_as_none(ty: &Type) -> Option<&Type> {
    (ty != &Type::Unknown).then_some(ty)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn infer_private_signature_name_type(
    segments: &[String],
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &mut PrivateBindings,
    signatures: Option<&FunctionSignatureMap>,
    adts: &AdtRegistry,
) -> Type {
    if let [name] = segments
        && let Some(index) = bindings.iter().rposition(|binding| binding.name == *name)
    {
        return infer_private_local_name_type(index, expected, bindings, adts);
    }
    if let Some(constructor) = private_nullary_constructor(
        segments,
        expected,
        current_module,
        current_package,
        uses,
        adts,
    ) {
        let args = expected
            .and_then(|expected| {
                unification::adt_args(expected, constructor.descriptor).map(<[Type]>::to_vec)
            })
            .unwrap_or_else(|| vec![Type::Unknown; constructor.descriptor.type_parameters.len()]);
        return adt::refined_constructed_type_from_args(constructor, &args);
    }
    private_name_value_type(
        segments,
        expected,
        current_module,
        current_package,
        uses,
        signatures,
        adts,
    )
}

fn private_nullary_constructor<'a>(
    segments: &[String],
    expected: Option<&Type>,
    current_module: Option<&str>,
    _current_package: Option<&str>,
    uses: &[UseDecl],
    adts: &'a AdtRegistry,
) -> Option<AdtConstructor<'a>> {
    let expected_constructor = (segments.len() == 1)
        .then_some(expected)
        .flatten()
        .and_then(|expected| adts.descriptor_for_type_prefer_module(expected, current_module))
        .and_then(|descriptor| {
            adts.constructor_for_descriptor(segments, descriptor, current_module, uses)
        })
        .filter(|constructor| constructor.variant.payload_fields.is_empty());
    expected_constructor.or_else(|| {
        match adts.nullary_constructor(segments, current_module, uses) {
            ConstructorLookup::Found(constructor) => Some(constructor),
            ConstructorLookup::Ambiguous => expected
                .and_then(|expected| {
                    adts.descriptor_for_type_prefer_module(expected, current_module)
                })
                .and_then(|descriptor| {
                    adts.constructor_for_descriptor(segments, descriptor, current_module, uses)
                })
                .filter(|constructor| constructor.variant.payload_fields.is_empty()),
            ConstructorLookup::Missing => None,
        }
    })
}

fn private_name_value_type(
    segments: &[String],
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    signatures: Option<&FunctionSignatureMap>,
    adts: &AdtRegistry,
) -> Type {
    // A name denotes the callable value, not the result of invoking it.
    // Lexical bindings have already taken precedence in the name reader.
    signatures
        .and_then(|signatures| {
            private_call_site_declared_signature(
                segments,
                current_module,
                current_package,
                uses,
                signatures,
            )
        })
        .map(|function| {
            if signatures
                .is_some_and(|signatures| signatures.explicit_calls.supports_inference(function))
            {
                return crate::call_resolution::generic::function_value_inference_type(
                    function, expected, adts,
                )
                .unwrap_or(Type::Unknown);
            }
            function.ty()
        })
        .unwrap_or(Type::Unknown)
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
    pub(super) accepted: bool,
}

impl PrivateSignatureInferContext<'_, '_> {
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
            } else if type_has_unknown(current) {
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
        let failure_count = *self.failures;
        let mut outcome = infer_private_signature_expr_type_with_expected_kind(
            expr,
            expected,
            self.current_module,
            self.current_package,
            self.uses,
            self.bindings,
            self.signatures_by_path,
            self.returns_by_path,
            self.adts,
            self.failures,
            false,
            self.retry_generic_arguments,
        );
        outcome.may_contribute &= *self.failures == failure_count;
        self.accepted &= outcome.accepted;
        outcome
    }

    pub(super) fn infer_admitted_outcome(
        &mut self,
        expr: &Expr,
        expected: &Type,
    ) -> PrivateExprInference {
        let failure_count = *self.failures;
        let mut outcome = infer_private_signature_expr_type_with_expected_kind(
            expr,
            Some(expected),
            self.current_module,
            self.current_package,
            self.uses,
            self.bindings,
            self.signatures_by_path,
            self.returns_by_path,
            self.adts,
            self.failures,
            true,
            self.retry_generic_arguments,
        );
        outcome.may_contribute &= *self.failures == failure_count;
        self.accepted &= outcome.accepted;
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
