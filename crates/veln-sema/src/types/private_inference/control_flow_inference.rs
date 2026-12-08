use super::*;

mod match_refinement;
use match_refinement::MatchRefinement;

pub(crate) fn infer_private_match_type(
    scrutinee: &Expr,
    arms: &[MatchArm],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let expected = expected.filter(|expected| !is_incomplete_compiler_covariant(expected));
    let scrutinee_expected = match infer_match_scrutinee_type_from_constructor_patterns(
        arms,
        context.current_module,
        context.uses,
        context.adts,
    ) {
        MatchScrutineePatternInference::Inferred(ty) => Some(ty),
        MatchScrutineePatternInference::Uninferred
        | MatchScrutineePatternInference::Ambiguous(_) => None,
    };
    let mut scrutinee_type = context.infer(scrutinee, scrutinee_expected.as_ref());
    let place = context.bindings.match_refinements.stable_place(scrutinee);
    if let Some(place) = place
        && context
            .bindings
            .match_refinements
            .for_expr(scrutinee)
            .is_none()
        && let Some(feasible) = context
            .bindings
            .match_refinements
            .feasible_type(place, context.bindings)
    {
        scrutinee_type = feasible.clone();
    }
    let refinement = place.and_then(|place| MatchRefinement::new(place, &scrutinee_type, context));
    infer_private_control_flow_results(
        arms.iter().map(|arm| (&arm.expr, Some(&arm.pattern))),
        Some(&scrutinee_type),
        refinement,
        expected,
        context,
    )
}

pub(crate) fn infer_private_if_result_type(
    condition: &Expr,
    then_branch: &Expr,
    else_if_branches: &[IfBranch],
    else_branch: &Option<Box<Expr>>,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let unit = Type::unit();
    let expected = if else_branch.is_none() {
        Some(&unit)
    } else {
        expected.filter(|expected| !is_incomplete_compiler_covariant(expected))
    };
    context.infer_expected_outcome(condition, &Type::bool());
    for branch in else_if_branches {
        context.infer_expected_outcome(&branch.condition, &Type::bool());
    }
    infer_private_control_flow_results(
        std::iter::once(then_branch)
            .chain(else_if_branches.iter().map(|branch| &branch.expr))
            .chain(else_branch.as_deref())
            .map(|branch| (branch, None)),
        None,
        None,
        expected,
        context,
    )
}

fn infer_private_control_flow_results<'a>(
    branches: impl Iterator<Item = (&'a Expr, Option<&'a Pattern>)>,
    scrutinee_type: Option<&Type>,
    mut refinement: Option<MatchRefinement>,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    // A partial expected type supplies context, not branch evidence. In
    // particular a masked call-bound row leaves record fields unknown; seeding
    // the result with that shape would erase the concrete callback and its
    // invocation effects. Join actual branch results while still checking and
    // selecting each branch under the original context.
    let join_actuals = expected.is_none_or(Type::contains_unknown);
    let mut result = expected
        .filter(|_| !join_actuals)
        .cloned()
        .unwrap_or(Type::Unknown);
    let mut joined_result = None;
    let mut join_failed = false;
    for (branch, pattern) in branches {
        let binding_count = context.bindings.len();
        context.bindings.begin_inference_transaction();
        let refinement_frames = context.bindings.match_refinements.frame_count();
        if let Some(pattern) = pattern {
            bind_private_control_flow_pattern(pattern, scrutinee_type, &mut refinement, context);
        }
        let admitted_context = expected.is_none()
            && joined_result.as_ref().is_some_and(
                crate::aggregate_type_join::AggregateTypeJoin::has_compiler_covariant_root,
            );
        let branch_expected = expected.cloned().or_else(|| {
            private_control_flow_branch_context(branch, &result, joined_result.as_ref(), context)
        });
        let outcome = infer_private_control_flow_branch(
            branch,
            branch_expected.as_ref(),
            admitted_context,
            context,
        );
        context
            .bindings
            .match_refinements
            .restore(refinement_frames);
        if !outcome.may_contribute {
            context.bindings.rollback_inference_transaction();
            context.bindings.truncate(binding_count);
            continue;
        }
        if !merge_private_control_flow_result(
            &mut result,
            &mut joined_result,
            &mut join_failed,
            outcome.ty,
            context.adts,
            join_actuals,
        ) {
            *context.failures += 1;
            context.bindings.rollback_inference_transaction();
        } else {
            context.bindings.commit_inference_transaction();
        }
        context.bindings.truncate(binding_count);
    }
    materialize_private_control_flow_result(result, joined_result, join_failed)
}

// Pattern scope construction is independent of branch result admission and joining.
fn bind_private_control_flow_pattern(
    pattern: &Pattern,
    scrutinee_type: Option<&Type>,
    refinement: &mut Option<MatchRefinement>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    let binding_count = context.bindings.len();
    let arm_type = refinement.as_mut().and_then(|refinement| {
        refinement.arm_type(pattern, scrutinee_type.unwrap_or(&Type::Unknown), context)
    });
    record_scoped_binding_count(context.bindings);
    collect_typed_pattern_bindings(
        pattern,
        arm_type
            .as_ref()
            .or(scrutinee_type)
            .unwrap_or(&Type::Unknown),
        context.current_module,
        context.uses,
        context.adts,
        context.bindings,
    );
    if let (Some(refinement), Some(arm_type)) = (refinement.as_ref(), arm_type) {
        // A complete catch-all binding denotes the same place, so a
        // nested match on it also refines the original scrutinee.
        if matches!(pattern.kind, PatternKind::Binding(_)) && context.bindings.len() > binding_count
        {
            context
                .bindings
                .link_match_refinement_alias(binding_count, refinement.place);
        }
        context
            .bindings
            .match_refinements
            .push_refinement(refinement.place, arm_type);
    }
}

// Context admission and expected-type checking are distinct policies. Keep
// their selection separate from branch joining and binding transactions.
fn infer_private_control_flow_branch(
    branch: &Expr,
    expected: Option<&Type>,
    admitted_context: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    match expected {
        Some(expected) if admitted_context => context.infer_admitted_outcome(branch, expected),
        Some(expected) => context.infer_expected_outcome(branch, expected),
        expected => context.infer_outcome(branch, expected),
    }
}

fn private_control_flow_branch_context(
    branch: &Expr,
    result: &Type,
    joined: Option<&crate::aggregate_type_join::AggregateTypeJoin>,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
    let inferred = match joined {
        Some(joined) if joined.has_compiler_covariant_root() => joined.expression_admitted_context(
            branch,
            context.adts,
            context.current_module,
            context.uses,
            &|name| context.projection_local_context(name),
        ),
        Some(joined)
            if joined.has_complete_domain()
                && !joined.has_incomplete_nested_refinement_domain() =>
        {
            joined.inference_type()
        }
        Some(_) => return None,
        None => result.clone(),
    };
    item_type_unknown_as_none(&inferred).cloned()
}

fn is_incomplete_compiler_covariant(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Named { identity, .. } | Type::VariantRefinement { identity, .. }
            if Type::is_compiler_covariant_identity(identity) && ty.contains_unknown()
    )
}

fn merge_private_control_flow_result(
    result: &mut Type,
    joined_result: &mut Option<crate::aggregate_type_join::AggregateTypeJoin>,
    join_failed: &mut bool,
    actual: Type,
    adts: &AdtRegistry,
    allow_join: bool,
) -> bool {
    if *result == Type::Unknown {
        *joined_result =
            crate::aggregate_type_join::AggregateTypeJoin::new_resolved_refinement(adts, &actual);
        *result = private_control_flow_recovery_type(&actual);
        return true;
    }
    if actual == Type::Unknown {
        return true;
    }
    if !allow_join {
        // Every contributing arm was checked against this complete expected
        // type. Keep that admitted type rather than widening a singleton back
        // to its ADT base and making the enclosing argument fail a second time.
        return true;
    }
    if *join_failed {
        return true;
    }
    if joined_result.is_none() && *result == actual {
        return true;
    }
    if let Some(joined) = joined_result.as_mut()
        && joined.try_join_resolved(adts, &actual)
    {
        return true;
    }
    if joined_result
        .as_ref()
        .is_some_and(|joined| joined.preserves_failed_control_flow_contribution(&actual))
    {
        return false;
    }
    *join_failed = true;
    *joined_result = None;
    false
}

fn private_control_flow_recovery_type(ty: &Type) -> Type {
    match ty {
        Type::VariantRefinement {
            name,
            identity,
            args,
            ..
        } => Type::resolved_named(name.clone(), identity.clone(), args.to_vec()),
        ty => ty.clone(),
    }
}

fn materialize_private_control_flow_result(
    recovery_type: Type,
    joined_result: Option<crate::aggregate_type_join::AggregateTypeJoin>,
    join_failed: bool,
) -> Type {
    if join_failed {
        recovery_type
    } else {
        joined_result
            .as_ref()
            .map(crate::aggregate_type_join::AggregateTypeJoin::result_type)
            .unwrap_or(recovery_type)
    }
}
