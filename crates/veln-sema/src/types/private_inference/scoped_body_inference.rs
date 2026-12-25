use super::*;
use crate::semantic_model::ResultRecovery;
use crate::types::TypeParameterIdentityContext;

pub(crate) fn private_tail_can_use_expected(
    function: &Function,
    expected: &Type,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> bool {
    let Some(BodyLineKind::Expr { expr }) = function.body.last().map(|line| &line.kind) else {
        return false;
    };
    tail_expr_can_use_expected(
        expr,
        expected,
        function.module_name.as_deref(),
        function.package_name.as_deref(),
        uses,
        adts,
    )
}

pub(crate) fn tail_expr_can_use_expected(
    expr: &Expr,
    expected: &Type,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> bool {
    match &expr.kind {
        ExprKind::List(_) => expected.vec_part().is_some(),
        ExprKind::Dict(_) => expected.dict_parts().is_some(),
        ExprKind::Record(fields) => record_tail_can_use_expected(fields, expected),
        ExprKind::NamePath { segments, .. } => nullary_constructor_tail_can_use_expected(
            segments,
            expected,
            current_module,
            uses,
            adts,
        ),
        ExprKind::Call { callee, .. } => constructor_tail_can_use_expected(
            callee,
            expected,
            current_module,
            current_package,
            uses,
            adts,
        ),
        ExprKind::Match { arms, .. } => arms.iter().all(|arm| {
            tail_expr_can_use_expected(
                &arm.expr,
                expected,
                current_module,
                current_package,
                uses,
                adts,
            )
        }),
        ExprKind::If {
            then_branch,
            else_if_branches,
            else_branch,
            ..
        } => {
            else_branch.is_some()
                && std::iter::once(then_branch.as_ref())
                    .chain(else_if_branches.iter().map(|branch| &branch.expr))
                    .chain(else_branch.as_deref())
                    .all(|branch| {
                        tail_expr_can_use_expected(
                            branch,
                            expected,
                            current_module,
                            current_package,
                            uses,
                            adts,
                        )
                    })
        }
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => matches!(
            body.last().map(|line| &line.kind),
            Some(BodyLineKind::Expr { expr })
                if tail_expr_can_use_expected(expr, expected, current_module, current_package, uses, adts)
        ),
        _ => false,
    }
}

fn nullary_constructor_tail_can_use_expected(
    segments: &[String],
    expected: &Type,
    current_module: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> bool {
    if segments.len() == 1
        && adts
            .descriptor_for_type_prefer_module(expected, current_module)
            .and_then(|descriptor| {
                adts.constructor_for_descriptor(segments, descriptor, current_module, uses)
            })
            .is_some_and(|constructor| constructor.variant.payload_fields.is_empty())
    {
        return true;
    }
    match adts.nullary_constructor(segments, current_module, uses) {
        ConstructorLookup::Found(constructor) => {
            unification::adt_args(expected, constructor.descriptor).is_some()
        }
        ConstructorLookup::Ambiguous => adts
            .descriptor_for_type_prefer_module(expected, current_module)
            .and_then(|descriptor| {
                adts.constructor_for_descriptor(segments, descriptor, current_module, uses)
            })
            .is_some_and(|constructor| constructor.variant.payload_fields.is_empty()),
        ConstructorLookup::Missing => false,
    }
}

fn record_tail_can_use_expected(fields: &[RecordField], expected: &Type) -> bool {
    if fields.is_empty() {
        return expected.dict_parts().is_some();
    }
    fields
        .iter()
        .all(|field| expected.record_field(&field.name).is_some())
}

fn constructor_tail_can_use_expected(
    callee: &Expr,
    expected: &Type,
    current_module: Option<&str>,
    _current_package: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> bool {
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        return false;
    };
    if segments.len() == 1
        && adts
            .descriptor_for_type_prefer_module(expected, current_module)
            .and_then(|descriptor| {
                adts.constructor_for_descriptor(segments, descriptor, current_module, uses)
            })
            .is_some_and(|constructor| !constructor.variant.payload_fields.is_empty())
    {
        return true;
    }
    matches!(
        adts.constructor(segments, current_module, uses),
        ConstructorLookup::Found(constructor)
            if unification::adt_args(expected, constructor.descriptor).is_some()
    )
}

pub(crate) fn infer_private_function_tail_type(
    function: &veln_ast::Function,
    uses: &[UseDecl],
    signatures_by_path: &FunctionSignatureMap,
    returns_by_path: &BTreeMap<FunctionKey, Type>,
    adts: &AdtRegistry,
) -> Type {
    #[cfg(test)]
    private_inference_counters::record_body_return_scan();

    let mut bindings = private_function_body_bindings(function, signatures_by_path);
    let mut failures = 0;
    let type_parameters = TypeParameterIdentityContext::for_function(function);
    let outcome = infer_private_body_type(
        &function.body,
        None,
        function.module_name.as_deref(),
        function.package_name.as_deref(),
        uses,
        (!function.type_binders.is_empty()).then_some(&type_parameters),
        &mut bindings,
        Some(signatures_by_path),
        returns_by_path,
        adts,
        &mut failures,
        None,
    );
    // A selected rejected value cannot determine the private return. An
    // aggregate can still have an independent type bound from clean members
    // even though evaluating the whole aggregate is refused. In the absence
    // of explicit selection evidence, ignore unrelated errors in the body.
    if !outcome
        .selected_constraints
        .as_ref()
        .unwrap_or(&outcome.recovery_only)
        .has_recovery()
    {
        outcome.ty
    } else {
        Type::Unknown
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn infer_private_body_type(
    body: &[BodyLine],
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    type_parameters: Option<&TypeParameterIdentityContext<'_>>,
    bindings: &mut PrivateBindings,
    signatures_by_path: Option<&FunctionSignatureMap>,
    returns_by_path: &BTreeMap<FunctionKey, Type>,
    adts: &AdtRegistry,
    failures: &mut usize,
    effect_declarations: Option<&EffectArgumentDeclarations<'_>>,
) -> PrivateExprInference {
    let mut context = PrivateSignatureInferContext {
        current_module,
        current_package,
        uses,
        type_parameters,
        bindings,
        signatures_by_path,
        returns_by_path,
        adts,
        failures,
        expected_is_admitted: false,
        retry_generic_arguments: true,
        independent_shapes: None,
        numeric_shapes: Default::default(),
        divisor_refusals: Default::default(),
        numeric_shape_only: false,
        in_http2_join_arguments: false,
        checked_http2_argument_calls: None,
        effect_declarations,
        accepted: true,
        in_defer: false,
    };
    infer_private_body_lines(body, expected, &mut context).tail
}

pub(super) struct PrivateBodyInference {
    tail: PrivateExprInference,
    statement_refused: bool,
}

impl PrivateBodyInference {
    pub(super) fn into_block_value(self) -> PrivateExprInference {
        let mut tail = self.tail;
        // An independent tail can establish the body type, but a block
        // produces no value when a required statement was refused. Attach
        // the refusal to this result so aggregate siblings can stay clean.
        if self.statement_refused {
            tail.recovery_only = ResultRecovery::divisor_statement();
            tail.selected_constraints = None;
        }
        tail
    }
}

pub(super) fn infer_private_body_lines(
    body: &[BodyLine],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateBodyInference {
    let binding_count = context.bindings.len();
    let mut tail = PrivateExprInference::successful(Type::unit());
    let mut body_may_contribute = true;
    let mut statement_refused = false;
    for (index, line) in body.iter().enumerate() {
        let line_expected = (index + 1 == body.len()).then_some(expected).flatten();
        let (line_tail, line_may_contribute) = if context.expected_is_admitted
            && let Some(expected) = line_expected
            && let BodyLineKind::Expr { expr } = &line.kind
        {
            // Resolve completion context only after preceding branch locals
            // have their own inferred types, not against the enclosing scope.
            let projected = crate::aggregate_type_join::expression_admitted_context(
                expr,
                expected,
                context.adts,
                context.current_module,
                context.uses,
                &|name| context.projection_local_context(name),
            );
            (context.infer_admitted_outcome(expr, &projected), true)
        } else if index + 1 == body.len()
            && let BodyLineKind::Expr { expr } = &line.kind
        {
            // A block tail belongs to the enclosing argument query. Honor its
            // shape-probe retry budget; reopening it here multiplies nested
            // subtree checks. Initializers use the same budget;
            // complete queries still infer and complete block-local monotypes.
            (context.infer_outcome(expr, line_expected), true)
        } else {
            infer_private_body_line(line, line_expected, context, &mut statement_refused)
        };
        if index + 1 != body.len() {
            statement_refused |= line_tail.value_has_divisor_refusal();
        }
        tail = line_tail;
        body_may_contribute &= line_may_contribute;
    }
    // A normal tail cannot certify a body whose new monotypes never completed.
    // Wait until all same-scope uses have run; captures belong to the enclosing
    // scope and retained schemes do not require monomorphic completion.
    context.accepted &= context.bindings[binding_count..]
        .iter()
        .all(|binding| binding.generic_scheme.is_some() || !binding.ty.contains_unknown());
    // Function return inference can use an independent tail even when a
    // preceding statement was refused.
    if tail.selected_constraints.is_none() && tail.accepted && tail.may_contribute {
        tail.selected_constraints = Some(tail.recovery_only.clone());
    }
    tail.may_contribute &= body_may_contribute;
    tail.accepted &= context.accepted;
    PrivateBodyInference {
        tail,
        statement_refused,
    }
}

fn infer_private_body_line(
    line: &BodyLine,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
    statement_refused: &mut bool,
) -> (PrivateExprInference, bool) {
    match &line.kind {
        BodyLineKind::Let {
            pattern,
            annotation,
            expr,
            ..
        } => infer_private_let_line(
            line,
            pattern,
            annotation.as_deref(),
            expr,
            context,
            statement_refused,
        ),
        BodyLineKind::Expr { expr } => (context.infer_outcome(expr, expected), true),
        BodyLineKind::Defer { body, .. } => {
            context.bindings.prepare_defer_body(body);
            context.bindings.begin_defer_capture();
            let in_defer = std::mem::replace(&mut context.in_defer, true);
            context.accepted &= !in_defer;
            let expected_is_admitted = context.expected_is_admitted;
            context.expected_is_admitted = false;
            // Like the body checker, infer the deferred result without an
            // expected type, then require Unit. Child rejection already lives
            // in the context and must survive the statement's recovery shape.
            let actual = context.infer_body_outcome(body, None);
            context.bindings.end_defer_capture();
            context.accepted &= actual.ty == Type::Unknown
                || crate::type_relations::is_assignable_with_registry(
                    &Type::unit(),
                    &actual.ty,
                    context.adts,
                );
            context.expected_is_admitted = expected_is_admitted;
            context.in_defer = in_defer;
            *statement_refused |= actual.whole_value_has_divisor_refusal();
            (PrivateExprInference::successful(Type::unit()), true)
        }
    }
}

fn infer_private_let_line(
    line: &BodyLine,
    pattern: &Pattern,
    annotation: Option<&str>,
    expr: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
    statement_refused: &mut bool,
) -> (PrivateExprInference, bool) {
    let (alias_source, refinement_source) = private_let_alias_sources(pattern, expr, context);
    let failures_before = *context.failures;
    let annotation_type =
        annotation.map(|annotation| infer_private_local_annotation(line, annotation, context));
    let scheme = (annotation.is_none() && matches!(pattern.kind, PatternKind::Binding(_)))
        .then(|| {
            private_transparent_generic_scheme(
                expr,
                context.bindings,
                context.current_module,
                context.current_package,
                context.uses,
                context.signatures_by_path,
            )
        })
        .flatten();
    let (ty, may_contribute, initializer_accepted, recovery_only, selected_constraints) =
        if let Some(scheme) = &scheme {
            // Retaining a scheme is not monotype selection. Bypass the value
            // query so an inert transparent alias does not reject its block.
            (scheme.ty(), true, true, Default::default(), None)
        } else {
            infer_private_let_initializer(
                expr,
                annotation_type,
                matches!(pattern.kind, PatternKind::Binding(_)),
                context,
            )
        };
    context.accepted &= initializer_accepted;
    let count = register_private_let_bindings(
        pattern,
        &ty,
        &recovery_only,
        selected_constraints.as_ref(),
        context,
    );
    if context.bindings.len() > count {
        context.bindings.link_monotype_alias(count, alias_source);
        // Like the body checker, inherit identity only from a reliable direct
        // lexical alias. Computed initializers and field reads are new values.
        if initializer_accepted
            && *context.failures == failures_before
            && let Some(place) = refinement_source
        {
            context.bindings.link_match_refinement_alias(count, place);
        }
    }
    if let Some(binding) = context.bindings.get_mut(count) {
        binding.generic_scheme = scheme;
    }
    *statement_refused |=
        let_initializer_refuses_statement(pattern, &recovery_only, selected_constraints.as_ref());
    (
        PrivateExprInference::successful(Type::unit()),
        may_contribute,
    )
}

fn let_initializer_refuses_statement(
    pattern: &Pattern,
    recovery_only: &ResultRecovery,
    selected_constraints: Option<&ResultRecovery>,
) -> bool {
    // A discard requires the entire initializer. A named aggregate may still
    // supply a clean selection even when one of its paths was refused.
    let discarded = matches!(pattern.kind, PatternKind::Wildcard);
    std::iter::once(recovery_only)
        .chain(selected_constraints)
        .any(|fact| fact.has_divisor_refusal() && (discarded || fact.is_whole()))
}

fn register_private_let_bindings(
    pattern: &Pattern,
    ty: &Type,
    recovery_only: &ResultRecovery,
    selected_constraints: Option<&ResultRecovery>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> usize {
    let pattern_accepted = private_let_pattern_accepted(
        pattern,
        ty,
        context.bindings,
        context.current_module,
        context.uses,
        context.adts,
    );
    context.accepted &= pattern_accepted;
    let count = context.bindings.len();
    if pattern_accepted {
        collect_typed_let_pattern_bindings(
            pattern,
            ty,
            context.current_module,
            context.uses,
            context.adts,
            context.bindings,
        );
    } else {
        // Keep the existing private-signature recovery shape for rejected
        // declarations. This cannot certify an invocation: rejection remains
        // in the enclosing query, independently of all recovered local types.
        collect_pattern_bindings(pattern, ty, context.bindings);
    }
    apply_pattern_result_facts(
        pattern,
        ty,
        Some(recovery_only),
        selected_constraints,
        &mut context.bindings[count..],
        Some(PatternResultContext {
            current_module: context.current_module,
            uses: context.uses,
            adts: context.adts,
        }),
    );
    count
}

fn infer_private_local_annotation(
    line: &BodyLine,
    annotation: &str,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let parsed = crate::type_syntax::parse_type_annotation(annotation);
    // Prior semantic validation survives even when canonicalization yields
    // a useful recovery type and no diagnostic is emitted by this query.
    let accepted = context.signatures_by_path.and_then(|signatures| {
        signatures.explicit_calls.local_annotation_accepted(
            &line.span,
            context.current_module,
            context.current_package,
        )
    });
    context.accepted &= parsed.is_ok() && accepted.unwrap_or(true);
    context.canonicalize_annotation_type(parsed.unwrap_or(Type::Unknown))
}

// Capture alias identities before checking the initializer or publishing locals.
// Only direct lexical aliases and qualified module roots share a read place.
fn private_let_alias_sources(
    pattern: &Pattern,
    expr: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (Option<usize>, Option<usize>) {
    let alias_source = matches!(pattern.kind, PatternKind::Binding(_))
        .then(|| context.bindings.transparent_local_index(expr))
        .flatten();
    context.bindings.match_refinements.prepare_module_root(
        expr,
        context
            .effect_declarations
            .map(|declarations| declarations.value_environment),
        context.current_module,
        context.current_package,
    );
    let module_alias = (matches!(pattern.kind, PatternKind::Binding(_))
        && matches!(&expr.kind, ExprKind::NamePath { segments, .. } if segments.len() > 1))
    .then(|| context.bindings.match_refinements.stable_place(expr))
    .flatten();
    let refinement_source = alias_source
        .filter(|&source| context.bindings[source].generic_scheme.is_none())
        .map(|source| context.bindings.match_refinements.binding_place(source))
        .or(module_alias);
    (alias_source, refinement_source)
}

fn infer_private_let_initializer(
    expr: &Expr,
    annotation_type: Option<Type>,
    single_binding: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (
    Type,
    bool,
    bool,
    crate::semantic_model::ResultRecovery,
    Option<crate::semantic_model::ResultRecovery>,
) {
    match annotation_type {
        Some(annotation_type) => {
            // A call can admit its arguments before its fixed result is
            // compared with this annotation. Keep completion tentative through
            // that comparison, including inside disposable numeric snapshots.
            context.bindings.begin_inference_transaction();
            let actual = context.infer_outcome(expr, Some(&annotation_type));
            let may_contribute = crate::type_relations::is_assignable_nested_with_registry(
                &annotation_type,
                &actual.ty,
                context.adts,
            );
            if !may_contribute {
                *context.failures += 1;
            }
            let accepted = may_contribute && actual.accepted;
            if accepted {
                context.bindings.commit_inference_transaction();
            } else {
                context.bindings.rollback_inference_transaction();
            }
            // Keep the written type separate from any value whose
            // initializer was established to be recovery only.
            let selected = if actual
                .selected_constraints
                .as_ref()
                .is_some_and(|fact| fact.is_whole())
                || (actual.selected_constraints.is_some()
                    && expression_outcome::annotated_payload_carrier(
                        &annotation_type,
                        context.current_module,
                        context.adts,
                    )) {
                actual.selected_constraints
            } else {
                None
            };
            (
                annotation_type,
                may_contribute,
                accepted,
                actual.recovery_only,
                selected,
            )
        }
        None => {
            let actual = context.infer_unannotated_initializer_outcome(expr, single_binding);
            (
                actual.ty,
                true,
                actual.accepted,
                actual.recovery_only,
                actual.selected_constraints,
            )
        }
    }
}

// Recovery-only queries without declaration facts use this canonicalizer.
// Private signature discovery and admission queries must instead use
// PrivateSignatureInferContext::canonicalize_annotation_type.
pub(crate) fn canonicalize_private_annotation_type(
    ty: Type,
    uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    type_parameters: Option<&TypeParameterIdentityContext<'_>>,
) -> Type {
    crate::types::signature_collection::canonicalize_type_effects_with_context(
        ty,
        uses,
        &[],
        current_module,
        current_package,
        &[],
        adts,
        &BTreeMap::new(),
        type_parameters,
    )
}

pub(crate) fn private_function_body_bindings(
    function: &veln_ast::Function,
    signatures_by_path: &FunctionSignatureMap,
) -> PrivateBindings {
    let signature = function.name.as_ref().and_then(|name| {
        signatures_by_path.get(&(
            function.package_name.clone(),
            function.module_name.clone(),
            name.clone(),
        ))
    });
    let mut bindings = PrivateBindings::for_function(function);
    if function.callsite.is_some() {
        bindings.push(Binding::builtin_callsite());
    }
    bindings.extend(
        function
            .params
            .iter()
            .enumerate()
            .filter(|(_, param)| {
                valid_value_binding_name(&param.name)
                    && !(function.callsite.is_some() && param.name == "callsite")
            })
            .map(|(index, param)| {
                let ty = if param.is_variadic {
                    signature
                        .and_then(|signature| signature.variadic.clone())
                        .map(Type::list)
                        .unwrap_or_else(|| function_body_param_type(param))
                } else {
                    signature
                        .and_then(|signature| signature.params.get(index).cloned())
                        .unwrap_or_else(|| function_body_param_type(param))
                };
                Binding::new(param.name.clone(), ty)
            }),
    );
    bindings
}
