use super::*;
use crate::types::TypeParameterIdentityContext;

mod function_values;
mod operators;

use function_values::infer_private_signature_name_type;
pub(crate) use operators::infer_private_binary_type;
use operators::infer_private_prefix_type;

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
    // A rejected producer's result shape is diagnostic context, not an
    // omitted-signature contribution. This is separate from whole-expression
    // admission: aggregates can retain earlier accepted members after an error.
    pub(super) recovery_only: crate::semantic_model::ResultRecovery,
    // Selected-value constraint evidence is independent of whole-expression
    // admission. None requires ordinary admission; Some records which selected
    // fields cannot contribute (an empty map certifies a clean selected value).
    // Names, records, and projections supply it; invoking a rejected lexical
    // selection also keeps its result ineligible.
    pub(super) selected_constraints: Option<crate::semantic_model::ResultRecovery>,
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
    let type_parameters = bindings.caller_type_parameters();
    let mut context = PrivateSignatureInferContext {
        current_module,
        current_package,
        uses,
        type_parameters: type_parameters.as_deref(),
        bindings,
        signatures_by_path,
        returns_by_path,
        adts,
        failures,
        expected_is_admitted,
        retry_generic_arguments,
        independent_shapes: None,
        numeric_shapes: Default::default(),
        accepted: true,
        in_defer: effect_declarations.is_some_and(|declarations| declarations.in_defer),
        numeric_shape_only,
        effect_declarations,
    };
    // The initial expression needs the same lexical numeric region as a
    // recursive query. Without it, mode discovery rebuilds an overlapping
    // prefix before the first real operand has entered its region. This
    // context is disposable, so its region is dropped with the query.
    let _region = context.enter_lexical_numeric_region(expr);
    let mut outcome = infer_private_expr_with_context(expr, expected, &mut context);
    outcome.accepted &=
        context.accepted && *context.failures == before && !outcome.needs_constructor_context;
    outcome.retain_selected_constraints(expr);
    outcome
}

fn infer_private_expr_with_context(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    #[cfg(test)]
    crate::operator_rules::record_numeric_private_work();
    context.bindings.record_defer_reference(expr);
    if let Some(ty) = infer_private_leaf_type(expr) {
        return PrivateExprInference::successful(ty);
    }
    // Dispatch by syntax before allocating a delegated outcome. Probing each
    // family with Option<PrivateExprInference> keeps several full outcomes on
    // every recursive operator/call frame, even for families it cannot use.
    match &expr.kind {
        ExprKind::Match { .. }
        | ExprKind::If { .. }
        | ExprKind::Begin { .. }
        | ExprKind::BranchBody { .. } => infer_private_branch_type(expr, expected, context),
        ExprKind::NamePath { .. }
        | ExprKind::List(_)
        | ExprKind::Dict(_)
        | ExprKind::Record(_)
        | ExprKind::Call { .. }
        | ExprKind::Perform { .. }
        | ExprKind::Handle { .. } => infer_private_value_type(expr, expected, context),
        ExprKind::SchemaDecode { .. }
        | ExprKind::SchemaEncode { .. }
        | ExprKind::SchemaValidate { .. }
        | ExprKind::FieldAccess { .. }
        | ExprKind::Try { .. } => infer_private_schema_type(expr, expected, context)
            .expect("schema expression dispatch must match its inference family"),
        ExprKind::Prefix { op, expr } => PrivateExprInference::successful(
            infer_private_prefix_type(*op, expr, expected, context),
        ),
        ExprKind::Binary { op, left, right } => PrivateExprInference::successful(
            infer_private_binary_type(*op, left, right, expected, context),
        ),
        _ => unreachable!("leaf expressions return before delegated inference"),
    }
}

impl PrivateExprInference {
    pub(super) fn signature_constraint_recovery(&self) -> crate::semantic_model::ResultRecovery {
        self.selected_constraints.clone().unwrap_or_else(|| {
            crate::semantic_model::ResultRecovery::whole(
                !self.accepted || !self.may_contribute || self.recovery_only.has_recovery(),
            )
        })
    }

    fn retain_selected_constraints(&mut self, expr: &Expr) {
        // A block/handler can return its tail's shape without admitting the
        // enclosing computation. Do not inherit selection evidence through it.
        if !matches!(
            expr.kind,
            ExprKind::NamePath { .. }
                | ExprKind::Record(_)
                | ExprKind::FieldAccess { .. }
                | ExprKind::Call { .. }
        ) {
            self.selected_constraints = None;
        }
    }

    pub(super) fn rejected(ty: Type) -> Self {
        Self {
            ty,
            may_contribute: false,
            accepted: false,
            recovery_only: Default::default(),
            selected_constraints: None,
            needs_constructor_context: false,
        }
    }

    pub(super) fn successful(ty: Type) -> Self {
        Self {
            ty,
            may_contribute: true,
            accepted: true,
            recovery_only: Default::default(),
            selected_constraints: None,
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
) -> PrivateExprInference {
    match &expr.kind {
        ExprKind::Match { scrutinee, arms } => PrivateExprInference::successful(
            infer_private_match_type(scrutinee, arms, expected, context),
        ),
        ExprKind::If {
            condition,
            then_branch,
            else_if_branches,
            else_branch,
        } => PrivateExprInference::successful(infer_private_if_result_type(
            condition,
            then_branch,
            else_if_branches,
            else_branch,
            expected,
            context,
        )),
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
            context.infer_body_outcome(body, expected)
        }
        _ => unreachable!("expression dispatched to its inference family"),
    }
}

fn infer_private_value_type(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    match &expr.kind {
        ExprKind::NamePath { segments, .. } => infer_private_signature_name_type(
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
        ),
        ExprKind::List(items) => infer_private_list_type(items, expected, context),
        ExprKind::Dict(entries) => infer_private_dict_type(entries, expected, context),
        ExprKind::Record(fields) => infer_private_record_type(fields, expected, context),
        ExprKind::Call { callee, args } => {
            // Explicit-instance results depend on accepting their written
            // substitution. A lexical callable can also carry a rejected
            // producer's shape. Fixed monomorphic/constructor recovery keeps
            // its independent declaration and admitted-payload information.
            let instance_result = matches!(callee.kind, ExprKind::TypeApply { .. })
                || callee.callee_name_path().is_some_and(|path| {
                    matches!(path, [name] if context.bindings.visible_index(name)
                        .is_some_and(|index| context.bindings[index].private_recovery_only.has_recovery()))
                });
            let rejected_selection = callee.callee_name_path().is_some_and(|path| {
                matches!(path, [name] if context.bindings.visible_index(name).is_some_and(|index| {
                    context.bindings[index].private_selected_constraints.as_ref().is_some_and(|fact| fact.has_recovery())
                }))
            });
            let ty = infer_private_signature_call_type(callee, args, expected, context);
            let mut outcome = PrivateExprInference::successful(ty);
            outcome.recovery_only =
                crate::semantic_model::ResultRecovery::whole(instance_result && !context.accepted);
            outcome.selected_constraints =
                rejected_selection.then(|| crate::semantic_model::ResultRecovery::whole(true));
            outcome
        }
        ExprKind::Perform {
            effect,
            operation,
            args,
            ..
        } => infer_private_effect_operation(effect, operation, args, context),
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
            context.infer_outcome(body, expected)
        }
        _ => unreachable!("expression dispatched to its inference family"),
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
        recovery_only: Default::default(),
        selected_constraints: None,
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
    pub(super) numeric_shapes: independent_shapes::NumericShapes,
    pub(crate) effect_declarations: Option<&'a EffectArgumentDeclarations<'a>>,
    pub(super) accepted: bool,
    pub(super) in_defer: bool,
    pub(super) numeric_shape_only: bool,
}

impl PrivateSignatureInferContext<'_, '_> {
    pub(super) fn canonicalize_annotation_type(&self, ty: Type) -> Type {
        let Some(declarations) = self.effect_declarations else {
            if let Some(signatures) = self.signatures_by_path {
                return signatures.canonicalize_annotation_type(
                    ty,
                    self.uses,
                    self.current_module,
                    self.current_package,
                    self.adts,
                    self.type_parameters,
                );
            }
            return canonicalize_private_annotation_type(
                ty,
                self.uses,
                self.current_module,
                self.current_package,
                self.adts,
                self.type_parameters,
            );
        };
        // Annotation validity and canonical identity are separate facts. Use
        // the same nominal declarations and companion access as effect lookup,
        // including queries that run after private signature discovery.
        crate::types::signature_collection::canonicalize_type_effects_with_context(
            ty,
            self.uses,
            &[],
            self.current_module,
            self.current_package,
            declarations.effects,
            self.adts,
            declarations.companion_access_targets,
            self.type_parameters,
        )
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

    fn enter_lexical_numeric_region(
        &mut self,
        expr: &Expr,
    ) -> Option<Box<crate::operator_rules::LexicalNumericShapes>> {
        let mut lexical = std::mem::take(&mut self.numeric_shapes.lexical);
        let previous = lexical.enter(expr, |name| {
            self.bindings
                .visible_index(name)
                .map(|index| self.bindings[index].ty.clone())
        });
        self.numeric_shapes.lexical = lexical;
        previous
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
        let previous_lexical = self.enter_lexical_numeric_region(expr);
        let failure_count = *self.failures;
        let previous_admitted = std::mem::replace(&mut self.expected_is_admitted, admitted);
        let previous_accepted = std::mem::replace(&mut self.accepted, true);
        // Nested expressions stay in the caller's rigid binder scope. Clearing
        // this context turns a legal fn(T) annotation into a different nominal
        // T and makes read-only admission disagree with body checking.
        // Pending initializer admission is distinct from an ordinary query and
        // must never consume or publish an ordinary shape-cache result.
        let shape = (!defer_constructor)
            .then(|| independent_shapes::prepare(expr, expected, self))
            .flatten();
        let mut outcome = match shape.as_ref().and_then(|shape| shape.cached()) {
            Some(outcome) => outcome,
            None => infer_private_expr_with_context(expr, expected, self),
        };
        self.apply_cyclic_effect_argument(expr, expected, &mut outcome);
        outcome.accepted &= self.accepted
            && *self.failures == failure_count
            && (defer_constructor || !outcome.needs_constructor_context);
        outcome.may_contribute &= *self.failures == failure_count;
        outcome.retain_selected_constraints(expr);
        if *self.failures == failure_count
            && let Some(shape) = shape
        {
            shape.retain(expr, self, &outcome);
        }
        self.expected_is_admitted = previous_admitted;
        self.accepted = previous_accepted && outcome.accepted;
        if let Some(previous) = previous_lexical {
            self.numeric_shapes.lexical = *previous;
        }
        outcome
    }

    // Keep witness recording off the recursive query frame: generated numeric
    // expressions need no observation buffers or lock guards on their stack.
    #[inline(never)]
    fn apply_cyclic_effect_argument(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        outcome: &mut PrivateExprInference,
    ) {
        if !self.numeric_shape_only
            && let Some(signatures) = self.signatures_by_path
        {
            if let Some(observations) = &signatures.effect_observations {
                observations.lock().unwrap().record(
                    expr,
                    expected,
                    &outcome.ty,
                    self.current_module,
                    self.current_package,
                );
            }
            if let Some(witness) = crate::types::call_query_facts::cyclic_effect_argument(
                &signatures.cyclic_effect_arguments,
                expr,
                expected,
                &outcome.ty,
                self.current_module,
                self.current_package,
                |actual| {
                    expected.is_some_and(|expected| {
                        !crate::type_relations::is_assignable_with_registry(
                            expected, actual, self.adts,
                        )
                    })
                },
            ) {
                outcome.ty = witness.clone();
            }
        }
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
        self.infer_body_outcome(body, expected).ty
    }

    pub(super) fn infer_body_outcome(
        &mut self,
        body: &[BodyLine],
        expected: Option<&Type>,
    ) -> PrivateExprInference {
        let binding_count = self.bindings.len();
        record_scoped_binding_count(self.bindings);
        let outcome = infer_private_body_lines(body, expected, self);
        self.bindings.truncate(binding_count);
        self.accepted &= outcome.accepted;
        outcome
    }
}
