use super::*;
use crate::semantic_model::ResultRecovery;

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
    let scrutinee_outcome = context.infer_outcome(scrutinee, scrutinee_expected.as_ref());
    let selection_refusal = match_selection_refusal(
        arms,
        &scrutinee_outcome,
        PatternResultContext {
            current_module: context.current_module,
            uses: context.uses,
            adts: context.adts,
        },
    );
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
    );
    infer_private_control_flow_results(
        arms.iter().map(|arm| (&arm.expr, Some(&arm.pattern))),
        Some(scope),
        expected,
        context,
    )
    .with_required_input_refusal(selection_refusal)
}

// Only arms before the first catch-all can test the scrutinee to select a
// result. The bindings installed by those patterns carry their own read facts.
fn match_selection_refusal(
    arms: &[MatchArm],
    scrutinee: &PrivateExprInference,
    context: PatternResultContext<'_>,
) -> ResultRecovery {
    // A catch-all does not read a payload. It cannot skip the statements
    // that precede production of the scrutinee itself.
    if scrutinee.recovery_only.is_divisor_statement()
        || scrutinee
            .selected_constraints
            .as_ref()
            .is_some_and(ResultRecovery::is_divisor_statement)
    {
        return ResultRecovery::divisor_statement();
    }
    if !scrutinee.has_rejected_value() {
        return ResultRecovery::default();
    }
    let mut refusal = ResultRecovery::default();
    for pattern in arms.iter().map(|arm| &arm.pattern).take_while(|pattern| {
        !matches!(
            pattern.kind,
            PatternKind::Wildcard | PatternKind::Binding(_)
        )
    }) {
        for fact in
            std::iter::once(&scrutinee.recovery_only).chain(scrutinee.selected_constraints.as_ref())
        {
            refusal = refusal.union(&pattern_selection_refusal(
                pattern,
                &scrutinee.ty,
                fact,
                context,
            ));
            if refusal.has_divisor_refusal() {
                return refusal;
            }
        }
    }
    refusal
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
    let mut condition_refusal = ResultRecovery::default();
    for guard in
        std::iter::once(condition).chain(else_if_branches.iter().map(|branch| &branch.condition))
    {
        let guard = context.infer_expected_outcome(guard, &Type::bool());
        if guard.value_has_divisor_refusal() {
            // The guard is evaluated before any result is selected; unlike a
            // payload path it cannot be ignored by a catch-all or projection.
            condition_refusal = ResultRecovery::divisor_statement();
        }
    }
    infer_private_control_flow_results(
        std::iter::once(then_branch)
            .chain(else_if_branches.iter().map(|branch| &branch.expr))
            .chain(else_branch.as_deref())
            .map(|branch| (branch, None)),
        None,
        expected,
        context,
    )
    .with_required_input_refusal(condition_refusal)
}

fn infer_private_control_flow_results<'a>(
    branches: impl Iterator<Item = (&'a Expr, Option<&'a Pattern>)>,
    mut scope: Option<PrivateMatchScope>,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let mut results = ControlFlowResults::new(expected);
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
    results.outcome(context.current_module, context.adts)
}

struct ControlFlowResults {
    result: Type,
    joined_result: Option<crate::aggregate_type_join::AggregateTypeJoin>,
    join_actuals: bool,
    join_failed: bool,
    has_branch_value: bool,
    has_selected_evidence: bool,
    has_rejected_value: bool,
    selected_fields: SelectedFieldResults,
    branch_refusals: ResultRecovery,
}

impl ControlFlowResults {
    fn new(expected: Option<&Type>) -> Self {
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
            has_rejected_value: false,
            selected_fields: SelectedFieldResults::default(),
            branch_refusals: ResultRecovery::default(),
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
        let selected_rejected = outcome
            .selected_constraints
            .as_ref()
            .is_some_and(|fact| fact.has_recovery());
        let selected_clean = outcome
            .selected_constraints
            .as_ref()
            .is_some_and(|fact| !fact.has_recovery());
        self.has_rejected_value |= selected_rejected || outcome.recovery_only.has_recovery();
        // An independently typed alternative can supply the joined type, but
        // it does not undo a refused evaluation on another result path.
        if pattern_accepted && outcome.recovery_only.has_divisor_refusal() {
            self.branch_refusals = self.branch_refusals.union(&outcome.recovery_only);
        }
        if !pattern_accepted
            || (!outcome.may_contribute && !selected_clean)
            || outcome.recovery_only.has_recovery()
            || selected_rejected
        {
            if pattern_accepted && selected_rejected {
                self.selected_fields
                    .consider(&outcome, context.current_module, context.adts);
            }
            return false;
        }
        let branch_accepted = outcome.accepted && outcome.may_contribute;
        self.has_branch_value = true;
        self.has_selected_evidence |= selected_clean;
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

    fn outcome(self, current_module: Option<&str>, adts: &AdtRegistry) -> PrivateExprInference {
        if !self.has_branch_value
            && let Some(outcome) = self.selected_fields.fallback_outcome(current_module, adts)
        {
            return retain_branch_refusals(outcome, self.branch_refusals, true);
        }
        let mut outcome =
            PrivateExprInference::successful(materialize_private_control_flow_result(
                self.result,
                self.joined_result,
                self.join_failed,
            ));
        // An expected/recovery shape alone is not a selected branch result. In
        // particular an all-rejected join must not become successful evidence.
        outcome.selected_constraints = if !self.has_branch_value && self.has_rejected_value {
            Some(crate::semantic_model::ResultRecovery::whole(true))
        } else if !self.join_failed {
            // A clean branch supplies the type, not a certificate that every
            // other branch's payloads can be read. Keep only paths belonging
            // to the joined carrier, without joining in any refused types.
            self.selected_fields
                .constraints_for(&outcome.ty, current_module, adts)
                .or_else(|| self.has_selected_evidence.then(ResultRecovery::default))
        } else {
            None
        };
        retain_branch_refusals(outcome, self.branch_refusals, !self.join_failed)
    }
}

fn retain_branch_refusals(
    mut outcome: PrivateExprInference,
    refusals: ResultRecovery,
    has_usable_shape: bool,
) -> PrivateExprInference {
    if refusals.is_whole() {
        return outcome.with_required_input_refusal(refusals);
    }
    if refusals.has_recovery() {
        if has_usable_shape {
            // Withhold the refused paths without poisoning a different field.
            let selected = outcome
                .selected_constraints
                .get_or_insert_with(Default::default);
            *selected = selected.union(&refusals);
        }
        outcome.recovery_only = refusals;
        outcome.accepted = false;
    }
    outcome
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
    record_constraints: ResultRecovery,
    nominal_constraints: BTreeMap<String, ResultRecovery>,
}

impl SelectedFieldResults {
    fn consider(
        &mut self,
        outcome: &PrivateExprInference,
        current_module: Option<&str>,
        adts: &AdtRegistry,
    ) {
        let Some(constraints) = outcome.selected_constraints.as_ref() else {
            return;
        };
        let candidate = independent_selected_payload_type(&outcome.ty, constraints);
        let paths = match &candidate {
            Type::Record(_) => &mut self.record_constraints,
            Type::Named { name, identity, .. } | Type::VariantRefinement { name, identity, .. } => {
                self.nominal_constraints
                    .entry(
                        selected_carrier_key(&candidate, name, identity, current_module, adts)
                            .into_owned(),
                    )
                    .or_default()
            }
            _ => return,
        };
        *paths = paths.union(constraints);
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

    fn constraints_for(
        &self,
        ty: &Type,
        current_module: Option<&str>,
        adts: &AdtRegistry,
    ) -> Option<ResultRecovery> {
        match ty {
            Type::Record(_) if self.record_constraints.has_recovery() => {
                Some(self.record_constraints.clone())
            }
            Type::Named { name, identity, .. } | Type::VariantRefinement { name, identity, .. }
                if !self.nominal_constraints.is_empty() =>
            {
                let key = selected_carrier_key(ty, name, identity, current_module, adts);
                self.nominal_constraints.get(key.as_ref()).cloned()
            }
            _ => None,
        }
    }

    fn fallback_outcome(
        &self,
        current_module: Option<&str>,
        adts: &AdtRegistry,
    ) -> Option<PrivateExprInference> {
        if self.failed {
            return None;
        }
        let ty = self
            .joined
            .as_ref()
            .map_or_else(|| self.result.clone(), |joined| Some(joined.result_type()))?;
        let constraints = self.constraints_for(&ty, current_module, adts);
        let mut outcome = PrivateExprInference::successful(ty);
        outcome.selected_constraints = constraints;
        Some(outcome)
    }
}

// Constructors carry descriptor identities. A complete annotation can survive
// a join as a lexical name; resolve it in scope without conflating declarations.
fn selected_carrier_key<'a>(
    ty: &Type,
    name: &str,
    identity: &'a str,
    current_module: Option<&str>,
    adts: &AdtRegistry,
) -> std::borrow::Cow<'a, str> {
    if identity == name
        && let Some(descriptor) = adts.descriptor_for_type_prefer_module(ty, current_module)
    {
        return std::borrow::Cow::Owned(descriptor.identity());
    }
    std::borrow::Cow::Borrowed(identity)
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
