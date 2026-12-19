use super::*;

mod match_refinement;
pub(crate) use match_refinement::PrivateMatchScope;
pub(super) use match_refinement::private_let_pattern_accepted;

pub(super) fn infer_private_match_type(
    scrutinee: &Expr,
    arms: &[MatchArm],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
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
    let mut selection = RequiredInputs::new(context);
    let scrutinee_outcome = context.infer_outcome(scrutinee, scrutinee_expected.as_ref());
    if scrutinee_outcome.awaiting_private_return {
        selection.observe(&scrutinee_outcome);
    }
    let selection_prefix_refusal = scrutinee_outcome.selection_prefix_for_binding();
    let rejected_selection =
        match_selection_refusal(arms, &scrutinee_outcome, &selection_prefix_refusal);
    let refused_scrutinee = scrutinee_outcome.divisor_refused;
    let prerequisites = scrutinee_outcome.tail_prerequisites();
    let scrutinee_type = scrutinee_outcome.ty;
    context.bindings.match_refinements.prepare_module_root(
        scrutinee,
        context
            .effect_declarations
            .map(|declarations| declarations.value_environment),
        context.current_module,
        context.current_package,
    );
    let scope = PrivateMatchScope::new(
        scrutinee,
        scrutinee_type,
        context.bindings,
        context.current_module,
        context.adts,
    )
    .with_result_facts(
        scrutinee_outcome.recovery_only,
        scrutinee_outcome.selected_constraints,
        selection_prefix_refusal,
    )
    .with_return_waits(scrutinee_outcome.awaiting_private_return, prerequisites);
    let results = infer_private_control_flow_results(
        arms.iter().map(|arm| (&arm.expr, Some(&arm.pattern))),
        Some(scope),
        expected,
        context,
    );
    let mut result = results.finish_selection(selection, rejected_selection, context);
    if refused_scrutinee && rejected_selection == ValueRefusal::None {
        // The arm's type can be independent, but selecting any of its paths
        // still requires evaluating the scrutinee (even for a catch-all).
        result.selection_prefix_refusal =
            crate::semantic_model::ResultRecovery::whole(ValueRefusal::ZeroDivisor);
    }
    result
}

// Selection tests consume the scrutinee, not just the type of its tail.
// Where an aggregate exposes independent paths, inspect only the parts the
// patterns actually test.
fn match_selection_refusal(
    arms: &[MatchArm],
    scrutinee: &PrivateExprInference,
    prefix: &crate::semantic_model::ResultRecovery,
) -> ValueRefusal {
    selection_tests(arms).fold(ValueRefusal::None, |refusal, pattern| {
        refusal
            | pattern_refusal(pattern, Some(&scrutinee.ty), prefix, true)
            | pattern_refusal(
                pattern,
                Some(&scrutinee.ty),
                &scrutinee.recovery_only,
                false,
            )
            | scrutinee
                .selected_constraints
                .as_ref()
                .filter(|_| !scrutinee.awaiting_private_return)
                .map_or(ValueRefusal::None, |fact| {
                    pattern_refusal(pattern, Some(&scrutinee.ty), fact, false)
                })
    })
}

fn selection_tests(arms: &[MatchArm]) -> impl Iterator<Item = &Pattern> {
    arms.iter().map(|arm| &arm.pattern).take_while(|pattern| {
        !matches!(
            pattern.kind,
            PatternKind::Wildcard | PatternKind::Binding(_)
        )
    })
}

fn pattern_tests_value(pattern: &Pattern) -> bool {
    match &pattern.kind {
        PatternKind::Wildcard | PatternKind::Binding(_) => false,
        PatternKind::Record(fields) => fields
            .iter()
            .any(|field| pattern_tests_value(&field.pattern)),
        _ => true,
    }
}

fn pattern_refusal(
    pattern: &Pattern,
    ty: Option<&Type>,
    recovery: &crate::semantic_model::ResultRecovery,
    prefix: bool,
) -> ValueRefusal {
    if !recovery.has_recovery()
        || matches!(
            pattern.kind,
            PatternKind::Wildcard | PatternKind::Binding(_)
        )
    {
        return ValueRefusal::None;
    }
    if recovery.is_whole() {
        return if !prefix || pattern_tests_value(pattern) {
            recovery.refusal()
        } else {
            ValueRefusal::None
        };
    }
    match &pattern.kind {
        PatternKind::Record(fields) => fields.iter().fold(ValueRefusal::None, |refusal, field| {
            let (ty, fact) = crate::semantic_model::select_pattern_field(ty, recovery, &field.name);
            refusal | pattern_refusal(&field.pattern, ty, &fact, prefix)
        }),
        PatternKind::Constructor { args, .. } => {
            args.iter()
                .enumerate()
                .fold(ValueRefusal::None, |refusal, (index, arg)| {
                    refusal
                        | pattern_refusal(
                            arg,
                            None,
                            &private_payload_constraints(recovery, index),
                            prefix,
                        )
                })
        }
        // A literal compares the value, not a selection from it.
        _ => recovery.refusal(),
    }
}

pub(super) fn infer_private_if_result_type(
    condition: &Expr,
    then_branch: &Expr,
    else_if_branches: &[IfBranch],
    else_branch: &Option<Box<Expr>>,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let unit = Type::unit();
    let expected = if else_branch.is_none() {
        Some(&unit)
    } else {
        expected.filter(|expected| !is_incomplete_compiler_covariant(expected))
    };
    let mut guards = RequiredInputs::new(context);
    for guard in
        std::iter::once(condition).chain(else_if_branches.iter().map(|branch| &branch.condition))
    {
        guards.observe(&context.infer_expected_outcome(guard, &Type::bool()));
    }
    let results = infer_private_control_flow_results(
        std::iter::once(then_branch)
            .chain(else_if_branches.iter().map(|branch| &branch.expr))
            .chain(else_branch.as_deref())
            .map(|branch| (branch, None)),
        None,
        expected,
        context,
    );
    results.finish_selection(guards, ValueRefusal::None, context)
}

fn infer_private_control_flow_results<'a>(
    branches: impl Iterator<Item = (&'a Expr, Option<&'a Pattern>)>,
    mut scope: Option<PrivateMatchScope>,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> ControlFlowResults {
    let mut results = ControlFlowResults::new(expected, context);
    for (branch, pattern) in branches {
        let binding_count = context.bindings.len();
        context.bindings.begin_inference_transaction();
        let refinement_frames = context.bindings.match_refinements.frame_count();
        let pattern_accepted = bind_private_control_flow_pattern(pattern, scope.as_mut(), context);
        let outcome = infer_private_control_flow_branch(
            branch,
            expected,
            &results.result,
            results.joined_result.as_ref(),
            context,
        );
        context
            .bindings
            .match_refinements
            .restore(refinement_frames);
        if results.consider(outcome, pattern_accepted, context) {
            context.bindings.commit_inference_transaction();
        } else {
            context.bindings.rollback_inference_transaction();
        }
        context.bindings.truncate(binding_count);
    }
    if scope.as_ref().is_some_and(|scope| !scope.is_exhaustive()) {
        *context.failures += 1;
        context.accepted = false;
    }
    results
}

struct ControlFlowResults {
    result: Type,
    joined_result: Option<crate::aggregate_type_join::AggregateTypeJoin>,
    join_actuals: bool,
    join_failed: bool,
    has_branch_value: bool,
    has_selected_evidence: bool,
    tail_prerequisites: BodyTailPrerequisites,
    value_refusal: ValueRefusal,
    recovery_only: ValueRefusal,
    selected_fields: SelectedFieldResults,
    selection_prefix_refusal: crate::semantic_model::ResultRecovery,
    refused_value_paths: crate::semantic_model::ResultRecovery,
    evaluations: RequiredInputs,
}

impl ControlFlowResults {
    fn new(expected: Option<&Type>, context: &PrivateSignatureInferContext<'_, '_>) -> Self {
        // Partial expectations provide context, not branch evidence. In
        // particular a masked row must not erase concrete callback effects.
        let join_actuals = expected.is_none_or(Type::contains_unknown);
        Self {
            result: expected
                .filter(|_| !join_actuals)
                .cloned()
                .unwrap_or(Type::Unknown),
            joined_result: None,
            join_actuals,
            join_failed: false,
            has_branch_value: false,
            has_selected_evidence: false,
            tail_prerequisites: Default::default(),
            value_refusal: ValueRefusal::None,
            recovery_only: ValueRefusal::None,
            selected_fields: SelectedFieldResults::default(),
            selection_prefix_refusal: Default::default(),
            refused_value_paths: Default::default(),
            evaluations: RequiredInputs::new(context),
        }
    }

    // Return computation admission separately from private signature evidence.
    // A clean selection may contribute even when an unrelated sibling failed,
    // but that failure must still roll back tentative local completion.
    fn consider(
        &mut self,
        outcome: PrivateExprInference,
        pattern_accepted: bool,
        context: &mut PrivateSignatureInferContext<'_, '_>,
    ) -> bool {
        self.evaluations.observe_evaluation(&outcome);
        let mut joins = context.bindings.recovery_joins.borrow_mut();
        joins.union_assign(
            &mut self.selection_prefix_refusal,
            &outcome.selection_prefix_for_binding(),
        );
        joins.union_assign(
            &mut self.refused_value_paths,
            &outcome.recovery_only.only_divisor_refusals(),
        );
        if let Some(selected) = &outcome.selected_constraints {
            joins.union_assign(
                &mut self.refused_value_paths,
                &selected.only_divisor_refusals(),
            );
        }
        let selected_rejected = outcome
            .selected_constraints
            .as_ref()
            .is_some_and(|fact| fact.has_recovery());
        let selected_clean = outcome
            .selected_constraints
            .as_ref()
            .is_some_and(|fact| !fact.has_recovery());
        if pattern_accepted {
            // A still-unknown recursive arm can be a prerequisite of the
            // join. Do not use the arm's evaluation wait, which a rejected
            // prefix has already cleared.
            if !outcome.has_rejected_value() {
                self.tail_prerequisites
                    .merge(&outcome.tail_prerequisites(), &mut joins);
            }
            self.recovery_only |= outcome.recovery_only.refusal();
        }
        self.value_refusal |= outcome.value_refusal();
        if !pattern_accepted
            || (!outcome.may_contribute && !selected_clean)
            || outcome.recovery_only.has_recovery()
            || selected_rejected
        {
            if pattern_accepted && selected_rejected {
                self.selected_fields
                    .consider(&outcome, context.adts, &mut joins);
            }
            return false;
        }
        let branch_accepted = outcome.accepted && outcome.may_contribute;
        // An unresolved branch (for example, a recursive call whose result
        // was withdrawn) cannot replace the evidence from a refused branch.
        let has_type_evidence = outcome.ty != Type::Unknown;
        self.has_branch_value |= has_type_evidence;
        self.has_selected_evidence |= has_type_evidence && selected_clean;
        if !merge_private_control_flow_result(
            &mut self.result,
            &mut self.joined_result,
            &mut self.join_failed,
            outcome.ty,
            context.adts,
            self.join_actuals,
        ) {
            *context.failures += 1;
            return false;
        }
        branch_accepted
    }

    fn finish_selection(
        self,
        inputs: RequiredInputs,
        refusal: ValueRefusal,
        context: &PrivateSignatureInferContext<'_, '_>,
    ) -> PrivateExprInference {
        let pending_selection = inputs.is_pending();
        let mut result = inputs.finish(self.outcome(context), refusal, context);
        if pending_selection && result.awaiting_private_return {
            let mut prerequisites = result.tail_prerequisites();
            prerequisites.merge(
                &BodyTailPrerequisites::pending(true),
                &mut context.bindings.recovery_joins.borrow_mut(),
            );
            result = result.with_tail_prerequisites(prerequisites);
        } else if pending_selection {
            result.may_contribute = false;
            result.selected_constraints = result
                .selected_constraints
                .filter(|fact| fact.has_recovery());
        }
        result
    }

    fn outcome(mut self, context: &PrivateSignatureInferContext<'_, '_>) -> PrivateExprInference {
        if !self.has_branch_value
            && let Some(mut outcome) = self.selected_fields.outcome()
        {
            outcome.selection_prefix_refusal = self.selection_prefix_refusal;
            return self
                .evaluations
                .defer_result(outcome, true, context)
                .with_tail_prerequisites(self.tail_prerequisites);
        }
        let mut outcome =
            PrivateExprInference::successful(materialize_private_control_flow_result(
                self.result,
                self.joined_result,
                self.join_failed,
            ));
        // An expected/recovery shape alone is not a selected branch result. In
        // particular an all-rejected join must not become successful evidence.
        if !self.has_branch_value {
            outcome = outcome.with_rejected_result(self.recovery_only);
        }
        outcome.selected_constraints =
            if !self.has_branch_value && self.value_refusal != ValueRefusal::None {
                Some(crate::semantic_model::ResultRecovery::whole(
                    self.value_refusal,
                ))
            } else if self.has_selected_evidence && !self.join_failed {
                Some(crate::semantic_model::ResultRecovery::default())
            } else {
                None
            };
        // An independent branch can establish the result type. It cannot
        // make a refused path in another branch evaluable. Keep those paths
        // as prerequisites rather than using them as the joined value's type.
        if self.has_branch_value {
            context.bindings.recovery_joins.borrow_mut().union_assign(
                &mut self.selection_prefix_refusal,
                &self.refused_value_paths,
            );
        }
        outcome.selection_prefix_refusal = self.selection_prefix_refusal;
        let usable_result = self.evaluations.is_pending()
            && !outcome.ty.contains_unknown()
            && !outcome.has_rejected_value();
        self.evaluations
            .defer_result(outcome, usable_result, context)
            .with_tail_prerequisites(self.tail_prerequisites)
    }
}

// Pattern admission is independent of the recovered branch result. A rejected
// pattern still visits its expression for context, but cannot commit bindings.
fn bind_private_control_flow_pattern(
    pattern: Option<&Pattern>,
    scope: Option<&mut PrivateMatchScope>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> bool {
    let accepted = match (pattern, scope) {
        (Some(pattern), Some(scope)) => scope.bind_arm(
            pattern,
            context.bindings,
            context.current_module,
            context.uses,
            context.adts,
        ),
        _ => true,
    };
    if !accepted {
        *context.failures += 1;
        context.accepted = false;
    }
    accepted
}

// Context admission and expected-type checking are distinct policies. Keep
// their selection separate from branch joining and binding transactions.
fn infer_private_control_flow_branch(
    branch: &Expr,
    expected: Option<&Type>,
    result: &Type,
    joined: Option<&crate::aggregate_type_join::AggregateTypeJoin>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let admitted_context = expected.is_none()
        && joined.is_some_and(
            crate::aggregate_type_join::AggregateTypeJoin::has_compiler_covariant_root,
        );
    let branch_expected = expected
        .cloned()
        .or_else(|| private_control_flow_branch_context(branch, result, joined, context));
    match branch_expected.as_ref() {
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

// Whole rejected branches cannot determine the result. Records and constructors
// can nevertheless expose independently checked fields or payloads after a join.
// Keep this fallback separate
// from ordinary recovery joins, which intentionally retain useful failed bounds.
#[derive(Default)]
struct SelectedFieldResults {
    result: Option<Type>,
    joined: Option<crate::aggregate_type_join::AggregateTypeJoin>,
    failed: bool,
    constraints: crate::semantic_model::ResultRecovery,
    recovery: crate::semantic_model::ResultRecovery,
}

impl SelectedFieldResults {
    fn consider(
        &mut self,
        outcome: &PrivateExprInference,
        adts: &AdtRegistry,
        joins: &mut crate::semantic_model::RecoveryJoins,
    ) {
        let Some(constraints) = outcome.selected_constraints.as_ref() else {
            return;
        };
        let candidate = independent_selected_payload_type(&outcome.ty, constraints);
        if !matches!(
            candidate,
            Type::Record(_) | Type::Named { .. } | Type::VariantRefinement { .. }
        ) {
            return;
        }
        joins.union_assign(&mut self.constraints, constraints);
        joins.union_assign(&mut self.recovery, &outcome.recovery_only);
        if self.result.as_ref() == Some(&candidate) {
            return;
        }
        if self.result.is_none() {
            self.joined = crate::aggregate_type_join::AggregateTypeJoin::new_resolved_refinement(
                adts, &candidate,
            );
            self.result = Some(candidate);
            return;
        }
        let result = self.result.as_mut().unwrap();
        merge_private_control_flow_result(
            result,
            &mut self.joined,
            &mut self.failed,
            candidate,
            adts,
            true,
        );
    }

    fn outcome(self) -> Option<PrivateExprInference> {
        if self.failed {
            return None;
        }
        let ty = materialize_private_control_flow_result(self.result?, self.joined, false);
        let mut outcome = PrivateExprInference::successful(ty);
        outcome.recovery_only = self.recovery;
        outcome.selected_constraints = Some(self.constraints);
        Some(outcome)
    }
}

pub(super) fn independent_selected_field_type(
    ty: &Type,
    constraints: &crate::semantic_model::ResultRecovery,
) -> Type {
    if !constraints.has_recovery() {
        return ty.clone();
    }
    match ty {
        Type::Record(fields) => Type::Record(
            fields
                .iter()
                .map(|(name, ty)| {
                    (
                        name.clone(),
                        independent_selected_field_type(ty, &constraints.field(name)),
                    )
                })
                .collect(),
        ),
        _ => Type::Unknown,
    }
}

// Constructor outcomes have already filtered their payload substitutions.
// Retain that independently inferred nominal shape while carrying the refused
// payload paths separately; expanding the ADT here would revisit recursive
// declarations and could erase clean nested payloads.
pub(super) fn independent_selected_payload_type(
    ty: &Type,
    constraints: &crate::semantic_model::ResultRecovery,
) -> Type {
    if !constraints.has_recovery() {
        return ty.clone();
    }
    if constraints.is_whole() {
        return Type::Unknown;
    }
    match ty {
        Type::Record(fields) => Type::Record(
            fields
                .iter()
                .map(|(name, ty)| {
                    (
                        name.clone(),
                        independent_selected_payload_type(ty, &constraints.field(name)),
                    )
                })
                .collect(),
        ),
        Type::Named { .. } | Type::VariantRefinement { .. } => ty.clone(),
        _ => Type::Unknown,
    }
}
