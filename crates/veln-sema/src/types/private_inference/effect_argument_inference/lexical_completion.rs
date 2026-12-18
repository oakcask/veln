use super::*;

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
    effect_declarations: EffectArgumentDeclarations<'_>,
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
            return binding.generic_scheme.is_none() && monotype_needs_context(&binding.ty);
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
    let argument_types = argument_types.get_or_init(|| {
        CheckedEffectArgumentTypes::new(
            functions
                .iter()
                .map(crate::types::FunctionPublication::from),
            explicit_calls,
        )
    });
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
        Some(&effect_declarations),
        false,
        true,
        false,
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
