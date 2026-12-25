use super::*;
use crate::types::TypeParameterIdentityContext;
use std::cell::{OnceCell, RefCell};
use std::sync::Arc;

use crate::call_resolution::generic::ExplicitCallTypes;

pub(crate) fn private_callback_return_constraint_can_update(
    segments: &[String],
    expected_callback: &Type,
    context: &PrivatePreludeCallbackReferenceContext<'_>,
) -> bool {
    private_callback_return_constraint(segments, expected_callback, context)
        .is_some_and(|(key, return_type)| context.returns_by_path.get(&key) != Some(return_type))
}

// Discovery and mutation must agree on the target and the admissible result.
// Equality and first-selection reservation remain consumer-owned: an equal
// result needs no discovery work, but still reserves the callback when applied.
fn private_callback_return_constraint<'a>(
    segments: &[String],
    expected_callback: &'a Type,
    context: &PrivatePreludeCallbackReferenceContext<'_>,
) -> Option<(FunctionKey, &'a Type)> {
    let Type::Function { return_type, .. } = expected_callback else {
        return None;
    };
    if return_type.contains_unknown() {
        return None;
    }
    let key = private_reference_name_path_target(
        segments,
        context.current_module,
        context.current_package,
        context.function_by_path,
        context.bindings,
    )?;
    if !context.omitted_private_returns.contains(&key) {
        return None;
    }
    let function = context.function_by_path.get(&key)?;
    let target_type_parameters = TypeParameterIdentityContext::function_parameters(function);
    if private_signature_contribution_has_foreign_type_parameter(
        return_type,
        &target_type_parameters,
    ) {
        return None;
    }
    if !private_tail_can_use_expected(function, return_type, context.uses, context.adts) {
        return None;
    }
    Some((key, return_type))
}

pub(crate) struct PrivatePreludeCallbackConstraintContext<'a> {
    pub(crate) current_module: Option<&'a str>,
    pub(crate) current_package: Option<&'a str>,
    pub(crate) uses: &'a [UseDecl],
    pub(crate) type_parameters: &'a TypeParameterIdentityContext<'a>,
    pub(crate) bindings: &'a mut PrivateBindings,
    pub(crate) function_by_path: &'a BTreeMap<FunctionKey, &'a Function>,
    pub(crate) omitted_private_returns: &'a BTreeSet<FunctionKey>,
    pub(crate) returns_by_path: &'a mut BTreeMap<FunctionKey, Type>,
    pub(crate) selected_callback_returns: &'a mut BTreeSet<FunctionKey>,
    pub(crate) adts: &'a AdtRegistry,
    pub(crate) changed: &'a mut bool,
    pub(super) divisor_probe: &'a PreludeCallbackDivisorProbe<'a>,
}

pub(crate) fn collect_private_prelude_callback_expr_constraints(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivatePreludeCallbackConstraintContext<'_>,
) {
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            collect_private_prelude_callback_call_constraints(callee, args, expected, context);
        }
        ExprKind::List(_)
        | ExprKind::Dict(_)
        | ExprKind::Record(_)
        | ExprKind::Perform { .. }
        | ExprKind::Handle { .. }
        | ExprKind::SchemaDecode { .. }
        | ExprKind::SchemaValidate { .. }
        | ExprKind::SchemaEncode { .. }
        | ExprKind::FieldAccess { .. }
        | ExprKind::Try { .. }
        | ExprKind::Prefix { .. }
        | ExprKind::If { .. }
        | ExprKind::Binary { .. } => {
            any_private_constraint_child(expr, expected, &mut |child, child_expected| {
                collect_private_prelude_callback_expr_constraints(child, child_expected, context);
                false
            });
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_private_prelude_callback_expr_constraints(scrutinee, None, context);
            let mut scope = context.divisor_probe.match_scope(
                scrutinee,
                arms,
                PatternResultContext {
                    current_module: context.current_module,
                    uses: context.uses,
                    adts: context.adts,
                },
                context.current_package,
                context.returns_by_path,
                context.bindings,
            );
            let binding_count = context.bindings.len();
            let refinement_frames = context.bindings.match_refinements.frame_count();
            for arm in arms {
                scope.bind_arm(
                    &arm.pattern,
                    context.bindings,
                    context.current_module,
                    context.uses,
                    context.adts,
                );
                collect_private_prelude_callback_expr_constraints(&arm.expr, expected, context);
                context
                    .bindings
                    .match_refinements
                    .restore(refinement_frames);
                context.bindings.truncate(binding_count);
            }
        }
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
            let binding_count = context.bindings.len();
            record_scoped_binding_count(context.bindings);
            collect_private_prelude_callback_body_constraints(
                body,
                expected,
                context.current_module,
                context.current_package,
                context.uses,
                context.type_parameters,
                context.function_by_path,
                context.omitted_private_returns,
                context.returns_by_path,
                context.selected_callback_returns,
                context.adts,
                context.changed,
                context.bindings,
                context.divisor_probe,
            );
            context.bindings.truncate(binding_count);
        }
        ExprKind::NamePath { segments, .. } => {
            if let Some(expected) = expected {
                collect_private_callback_return_constraint_for_segments(
                    segments, expected, context,
                );
            }
        }
        ExprKind::Missing
        | ExprKind::Hole { .. }
        | ExprKind::StringLiteral(_)
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral { .. }
        | ExprKind::BoolLiteral(_)
        | ExprKind::Unit
        | ExprKind::TypeApply { .. } => {}
    }
}

pub(crate) fn collect_private_prelude_callback_call_constraints(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivatePreludeCallbackConstraintContext<'_>,
) {
    let mut failures = 0;
    let Some(call) = private_prelude_callback_call_context(
        callee,
        args,
        expected,
        &mut PrivateSignatureInferContext {
            current_module: context.current_module,
            current_package: context.current_package,
            uses: context.uses,
            type_parameters: Some(context.type_parameters),
            bindings: context.bindings,
            signatures_by_path: None,
            returns_by_path: &*context.returns_by_path,
            adts: context.adts,
            failures: &mut failures,
            expected_is_admitted: false,
            retry_generic_arguments: true,
            independent_shapes: None,
            numeric_shapes: Default::default(),
            divisor_refusals: Default::default(),
            numeric_shape_only: false,
            in_http2_join_arguments: false,
            checked_http2_argument_calls: None,
            effect_declarations: None,
            accepted: true,
            in_defer: false,
        },
        context.function_by_path,
        context.divisor_probe,
    ) else {
        return;
    };
    match call {
        PreludeCallbackCall::Context(params) => {
            for (arg, param) in args.iter().zip(&params) {
                collect_private_prelude_callback_expr_constraints(arg, Some(param), context);
            }
        }
        PreludeCallbackCall::Refused => {
            // The helper supplies no context, but a nested use can have its own.
            for arg in args {
                collect_private_prelude_callback_expr_constraints(arg, None, context);
            }
        }
    }
}

pub(super) struct CallbackDivisorDeclarations<'a> {
    functions: &'a [FunctionSignature],
    explicit_calls: &'a Arc<ExplicitCallTypes>,
    signatures: OnceCell<FunctionSignatureMap>,
}

impl<'a> CallbackDivisorDeclarations<'a> {
    pub(super) fn new(
        functions: &'a [FunctionSignature],
        explicit_calls: &'a Arc<ExplicitCallTypes>,
    ) -> Self {
        Self {
            functions,
            explicit_calls,
            signatures: OnceCell::new(),
        }
    }

    fn signatures(&self) -> &FunctionSignatureMap {
        self.signatures
            .get_or_init(|| signatures_by_path(self.functions, self.explicit_calls))
    }
}

pub(super) struct PreludeCallbackDivisorProbe<'a> {
    body: &'a [BodyLine],
    candidates: RefCell<DivisorCandidates>,
    declarations: Option<&'a CallbackDivisorDeclarations<'a>>,
}

impl<'a> PreludeCallbackDivisorProbe<'a> {
    pub(super) fn new(
        body: &'a [BodyLine],
        declarations: Option<&'a CallbackDivisorDeclarations<'a>>,
    ) -> Self {
        Self {
            body,
            candidates: RefCell::default(),
            declarations,
        }
    }

    fn value_signatures(
        &self,
        expr: &Expr,
        bindings: &PrivateBindings,
    ) -> Option<&FunctionSignatureMap> {
        let declarations = self.declarations?;
        let mut candidates = self.candidates.borrow_mut();
        (candidates.in_body(self.body) && candidates.may_carry_recovery(expr, bindings))
            .then(|| declarations.signatures())
    }

    // Discovery and collection need the same arm-local bindings. Probe without
    // completing outer bindings and keep recovery on its selected path, not
    // on every value bound by the pattern or every call in the arm.
    pub(super) fn match_scope(
        &self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        context: PatternResultContext<'_>,
        current_package: Option<&str>,
        returns_by_path: &FunctionReturnMap,
        bindings: &mut PrivateBindings,
    ) -> PrivateMatchScope {
        let expected = match infer_match_scrutinee_type_from_constructor_patterns(
            arms,
            context.current_module,
            context.uses,
            context.adts,
        ) {
            MatchScrutineePatternInference::Inferred(ty) => Some(ty),
            MatchScrutineePatternInference::Uninferred
            | MatchScrutineePatternInference::Ambiguous(_) => None,
        };
        let signatures = self.value_signatures(scrutinee, bindings);
        bindings.begin_inference_transaction();
        let outcome = infer_private_signature_expr_type_with_failures(
            scrutinee,
            expected.as_ref(),
            context.current_module,
            current_package,
            context.uses,
            bindings,
            signatures,
            returns_by_path,
            context.adts,
            &mut 0,
        );
        bindings.rollback_inference_transaction();
        PrivateMatchScope::new(
            scrutinee,
            outcome.ty,
            bindings,
            context.current_module,
            context.adts,
        )
        .with_result_facts(outcome.recovery_only, outcome.selected_constraints)
    }
}

pub(super) fn collect_prelude_callback_let_bindings(
    pattern: &Pattern,
    expr: &Expr,
    annotation: Option<Type>,
    context: &PrivateCallbackBindingContext<'_, '_>,
    bindings: &mut PrivateBindings,
    probe: &PreludeCallbackDivisorProbe<'_>,
) {
    let outcome = probe
        .value_signatures(expr, bindings)
        .and_then(|signatures| {
            bindings.begin_inference_transaction();
            let outcome = infer_private_signature_expr_type_with_failures(
                expr,
                annotation.as_ref(),
                context.current_module,
                context.current_package,
                context.uses,
                bindings,
                Some(signatures),
                context.returns_by_path,
                context.adts,
                &mut 0,
            );
            bindings.rollback_inference_transaction();
            outcome.value_has_divisor_refusal().then_some(outcome)
        });
    let binding_count = bindings.len();
    collect_private_callback_let_bindings(pattern, expr, annotation, context, bindings);
    // Leave the ordinary binding type and alias selection alone. Only add the
    // provenance the declaration-aware query recovered from required inputs.
    if let Some(outcome) = outcome {
        apply_pattern_result_facts(
            pattern,
            &Type::Unknown,
            Some(&outcome.recovery_only),
            outcome.selected_constraints.as_ref(),
            &mut bindings[binding_count..],
            None,
        );
    }
}

pub(super) enum PreludeCallbackCall {
    Context(Vec<Type>),
    Refused,
}

// Discovery and publication both need the same admission decision. Shape
// inference alone is insufficient: a refused argument may still have Vec<Int>
// shape, and another argument can need evaluation even if it supplied no type.
pub(super) fn private_prelude_callback_call_context(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
    function_by_path: &FunctionAstMap<'_>,
    probe: &PreludeCallbackDivisorProbe<'_>,
) -> Option<PreludeCallbackCall> {
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        return None;
    };
    let name = private_prelude_constraint_name(
        segments,
        context.current_module,
        context.current_package,
        function_by_path,
    )?;
    crate::source_less_lookup::prelude_symbol(name)?;
    let mut candidates = probe.candidates.borrow_mut();
    if !candidates.in_body(probe.body) {
        return prelude_callback_params(name, args, expected, context)
            .map(PreludeCallbackCall::Context);
    }

    // An unselected callback may have an incomplete return. Probe for divisor
    // provenance, not general expression failure or a complete call instance.
    context.bindings.begin_inference_transaction();
    let call = prelude_callback_params(name, args, expected, context).map(|params| {
        let refused = args.iter().enumerate().any(|(index, arg)| {
            candidates.may_carry_recovery(arg, context.bindings)
                && callback_argument_blocks_context(
                    arg,
                    params.get(index),
                    context,
                    probe.declarations,
                )
        });
        if refused {
            PreludeCallbackCall::Refused
        } else {
            PreludeCallbackCall::Context(params)
        }
    });
    // Type lookup can tentatively complete lexical bindings. Keep the original
    // behavior on the admitted path, but never commit those writes on refusal.
    if matches!(call, Some(PreludeCallbackCall::Refused)) {
        context.bindings.rollback_inference_transaction();
    } else {
        context.bindings.commit_inference_transaction();
    }
    call
}

fn callback_argument_blocks_context(
    arg: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
    declarations: Option<&CallbackDivisorDeclarations<'_>>,
) -> bool {
    // The existing return-shape lookup does not evaluate arguments of a
    // declared call. Inspect those evaluations in a separate read-only query.
    context.bindings.begin_inference_transaction();
    let outcome = PrivateSignatureInferContext {
        current_module: context.current_module,
        current_package: context.current_package,
        uses: context.uses,
        type_parameters: context.type_parameters,
        bindings: context.bindings,
        signatures_by_path: declarations.map(CallbackDivisorDeclarations::signatures),
        returns_by_path: context.returns_by_path,
        adts: context.adts,
        failures: &mut 0,
        expected_is_admitted: false,
        retry_generic_arguments: true,
        independent_shapes: None,
        numeric_shapes: Default::default(),
        divisor_refusals: Default::default(),
        numeric_shape_only: false,
        in_http2_join_arguments: false,
        checked_http2_argument_calls: None,
        effect_declarations: None,
        accepted: true,
        in_defer: context.in_defer,
    }
    .infer_outcome(arg, expected);
    context.bindings.rollback_inference_transaction();
    outcome.divisor_refusals.pending_operand
        || outcome.value_has_divisor_refusal()
        || (outcome.divisor_refusals.present && !outcome.accepted)
}

fn prelude_callback_params(
    name: &str,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Vec<Type>> {
    let input_type = private_prelude_input_arg(args, name).map(|arg| context.infer(arg, None));
    let (mut params, _) =
        crate::prelude::prelude_signature_with_input(name, expected, input_type.as_ref())?;
    if name == "vec_try_map_with" {
        let context_type = args.first().map(|arg| context.infer(arg, None));
        apply_vec_try_map_with_context_param(&mut params, context_type);
    }
    Some(params)
}

pub(crate) fn apply_vec_try_map_with_context_param(
    params: &mut [Type],
    context_type: Option<Type>,
) {
    let Some(context_type) = context_type else {
        return;
    };
    if let Some(param) = params.first_mut() {
        *param = context_type.clone();
    }
    let Some(Type::Function {
        params: callback_params,
        ..
    }) = params.get_mut(2)
    else {
        return;
    };
    if let Some(callback_context) = callback_params.first_mut() {
        *callback_context = context_type;
    }
}

pub(crate) fn private_prelude_constraint_name<'a>(
    segments: &'a [String],
    current_module: Option<&str>,
    current_package: Option<&str>,
    function_by_path: &BTreeMap<FunctionKey, &Function>,
) -> Option<&'a str> {
    match segments {
        [name]
            if !function_by_path.contains_key(&(
                current_package.map(str::to_string),
                current_module.map(str::to_string),
                name.clone(),
            )) =>
        {
            Some(name)
        }
        [module, name] if crate::source_less_lookup::is_reserved_source_less_module(module) => {
            Some(name)
        }
        _ => None,
    }
}

pub(crate) fn collect_private_callback_return_constraint_for_segments(
    segments: &[String],
    expected_callback: &Type,
    context: &mut PrivatePreludeCallbackConstraintContext<'_>,
) {
    let Some((key, return_type)) = private_callback_return_constraint(
        segments,
        expected_callback,
        &PrivatePreludeCallbackReferenceContext {
            current_module: context.current_module,
            current_package: context.current_package,
            uses: context.uses,
            bindings: context.bindings,
            omitted_private_returns: context.omitted_private_returns,
            returns_by_path: context.returns_by_path,
            function_by_path: context.function_by_path,
            adts: context.adts,
            divisor_probe: context.divisor_probe,
        },
    ) else {
        return;
    };
    if !context.selected_callback_returns.insert(key.clone()) {
        return;
    }
    if context.returns_by_path.get(&key) == Some(return_type) {
        return;
    }
    context.returns_by_path.insert(key, return_type.clone());
    *context.changed = true;
}

#[cfg(test)]
mod tests;
