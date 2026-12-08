use super::*;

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
    let scrutinee_type = context.infer(scrutinee, scrutinee_expected.as_ref());
    infer_private_control_flow_results(
        arms.iter().map(|arm| (&arm.expr, Some(&arm.pattern))),
        Some(&scrutinee_type),
        expected,
        context,
        false,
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
        expected,
        context,
        true,
    )
}

fn infer_private_control_flow_results<'a>(
    branches: impl Iterator<Item = (&'a Expr, Option<&'a Pattern>)>,
    scrutinee_type: Option<&Type>,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
    check_expected: bool,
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
        if let Some(pattern) = pattern {
            record_scoped_binding_count(context.bindings);
            collect_typed_pattern_bindings(
                pattern,
                scrutinee_type.unwrap_or(&Type::Unknown),
                context.current_module,
                context.uses,
                context.adts,
                context.bindings,
            );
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
            check_expected,
            context,
        );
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

// Context admission and expected-type checking are distinct policies. Keep
// their selection separate from branch joining and binding transactions.
fn infer_private_control_flow_branch(
    branch: &Expr,
    expected: Option<&Type>,
    admitted_context: bool,
    check_expected: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    match expected {
        Some(expected) if admitted_context => context.infer_admitted_outcome(branch, expected),
        Some(expected) if check_expected => context.infer_expected_outcome(branch, expected),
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
        merge_expected_private_control_flow_result(result, &actual);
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

fn merge_expected_private_control_flow_result(result: &mut Type, actual: &Type) {
    let common_base = match (&*result, actual) {
        (
            Type::VariantRefinement {
                name,
                identity,
                args,
                ..
            },
            Type::VariantRefinement {
                identity: actual_identity,
                args: actual_args,
                ..
            }
            | Type::Named {
                identity: actual_identity,
                args: actual_args,
                ..
            },
        ) if identity == actual_identity && args == actual_args => Some(Type::resolved_named(
            name.clone(),
            identity.clone(),
            args.to_vec(),
        )),
        (
            Type::Named {
                name,
                identity,
                args,
            },
            Type::VariantRefinement {
                identity: actual_identity,
                args: actual_args,
                ..
            },
        ) if identity == actual_identity && args == actual_args => Some(Type::resolved_named(
            name.clone(),
            identity.clone(),
            args.to_vec(),
        )),
        _ => None,
    };
    if let Some(common_base) = common_base {
        *result = common_base;
    }
}
