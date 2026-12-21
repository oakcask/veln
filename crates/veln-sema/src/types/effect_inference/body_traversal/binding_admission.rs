use super::*;

// Resolve the initializer before publishing its bindings. Scheme retention,
// monotype alias groups, and bound rows all belong to this binding boundary.
pub(super) fn visit_effect_initializer(
    pattern: &veln_ast::Pattern,
    annotation: &Option<String>,
    expr: &Expr,
    location: (Option<&str>, Option<&str>),
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
    mut visit: impl FnMut(&Expr, Option<&Type>, &mut PrivateBindings),
) {
    let (current_module, current_package) = location;
    let mut ty = initializer_annotation_type(annotation.as_deref(), location, context, bindings);
    let alias_source = matches!(pattern.kind, PatternKind::Binding(_))
        .then(|| bindings.transparent_local_index(expr))
        .flatten();
    let (call_bound_effect_row, scheme) = {
        let expr_context = context.expression_context(current_module, current_package, bindings);
        (
            call_bound_effect_row_for_expr(expr, &expr_context),
            initializer_scheme(pattern, annotation.as_deref(), expr, &expr_context),
        )
    };
    visit(expr, annotation.as_ref().map(|_| &ty), bindings);
    let result_facts = scheme.is_none().then(|| {
        result_facts_for_effect_expr(
            expr,
            annotation.as_ref().map(|_| &ty),
            &context.expression_context(current_module, current_package, bindings),
        )
    });
    // The evaluated initializer may have completed an outer monotype. Save
    // its result under that committed state, not the pre-visit recovery shape.
    if ty == Type::Unknown
        && let Some(initializer_type) = value_type_for_effect_expr(
            expr,
            &context.expression_context(current_module, current_package, bindings),
        )
    {
        ty = initializer_type;
    }
    // A rejected concrete constructor still has independently declared payload
    // structure. Keep it for clean sibling selection, together with its refusal
    // paths; it is not accepted invocation or omitted-signature evidence.
    if ty == Type::Unknown
        && let Some(result_facts) = &result_facts
    {
        ty = result_facts.ty.clone();
    }
    canonicalize_binding_effects(&mut ty, current_module, current_package, context);
    let binding_count = admit_initializer_bindings(
        pattern,
        expr,
        &ty,
        alias_source,
        location,
        context,
        bindings,
    );
    if let Some(result_facts) = result_facts {
        result_facts.apply_to_pattern(
            pattern,
            &ty,
            &mut bindings[binding_count..],
            PatternResultContext {
                current_module,
                uses: context.uses,
                adts: context.adts,
            },
        );
    }
    if matches!(pattern.kind, PatternKind::Binding(_))
        && let Some(binding) = bindings.get_mut(binding_count)
    {
        binding.call_bound_effect_row = call_bound_effect_row;
        binding.generic_scheme = scheme;
    }
}

fn initializer_annotation_type(
    annotation: Option<&str>,
    location: (Option<&str>, Option<&str>),
    context: &FunctionEffectContext<'_>,
    bindings: &PrivateBindings,
) -> Type {
    let (current_module, current_package) = location;
    let type_parameters = bindings.caller_type_parameters();
    let mut ty = canonicalize_private_annotation_type(
        parse_type_or_unknown(annotation),
        context.uses,
        current_module,
        current_package,
        context.adts,
        type_parameters.as_deref(),
    );
    canonicalize_binding_effects(&mut ty, current_module, current_package, context);
    ty
}

// Publish pattern bindings and their aliases only after initializer evaluation.
fn admit_initializer_bindings(
    pattern: &veln_ast::Pattern,
    expr: &Expr,
    ty: &Type,
    alias_source: Option<usize>,
    location: (Option<&str>, Option<&str>),
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
) -> usize {
    let (current_module, current_package) = location;
    bindings.match_refinements.prepare_module_root(
        expr,
        Some(context.value_environment),
        current_module,
        current_package,
    );
    let module_alias = (matches!(pattern.kind, PatternKind::Binding(_))
        && matches!(&expr.kind, ExprKind::NamePath { segments, .. } if segments.len() > 1))
    .then(|| bindings.match_refinements.stable_place(expr))
    .flatten();
    let binding_count = bindings.len();
    collect_typed_let_pattern_bindings(
        pattern,
        ty,
        current_module,
        context.uses,
        context.adts,
        bindings,
    );
    if bindings.len() > binding_count {
        bindings.link_monotype_alias(binding_count, alias_source);
        if let Some(place) = module_alias
            && bindings
                .match_refinements
                .feasible_type(place, bindings)
                .is_some_and(|source| {
                    crate::type_relations::is_assignable_with_registry(ty, source, context.adts)
                })
        {
            bindings.link_match_refinement_alias(binding_count, place);
        }
    }
    binding_count
}

// Only transparent, unannotated single-name initializers retain a declaration
// scheme. Query it before visiting nested regions or publishing the binding.
fn initializer_scheme(
    pattern: &veln_ast::Pattern,
    annotation: Option<&str>,
    expr: &Expr,
    context: &ExprEffectContext<'_>,
) -> Option<std::sync::Arc<FunctionSignature>> {
    if annotation.is_some() || !matches!(pattern.kind, PatternKind::Binding(_)) {
        return None;
    }
    let EffectValueType::Function(function) = effect_value_type_for_expr(expr, context)? else {
        return None;
    };
    context
        .explicit_calls
        .supports_scheme(function)
        .then(|| std::sync::Arc::new(function.clone()))
}

pub(super) fn canonicalize_binding_effects(
    ty: &mut Type,
    current_module: Option<&str>,
    current_package: Option<&str>,
    context: &FunctionEffectContext<'_>,
) {
    match ty {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => {}
        Type::Named { args, .. } | Type::VariantRefinement { args, .. } => {
            for arg in args {
                canonicalize_binding_effects(arg, current_module, current_package, context);
            }
        }
        Type::Record(fields) => {
            for (_, field) in fields {
                canonicalize_binding_effects(field, current_module, current_package, context);
            }
        }
        Type::Function {
            params,
            variadic,
            return_type,
            effects,
        } => {
            for param in params {
                canonicalize_binding_effects(param, current_module, current_package, context);
            }
            if let Some(variadic) = variadic {
                canonicalize_binding_effects(variadic, current_module, current_package, context);
            }
            canonicalize_binding_effects(return_type, current_module, current_package, context);
            for effect in effects {
                let segments = effect.split("::").map(str::to_string).collect::<Vec<_>>();
                if let Some(canonical) = canonical_user_effect_label(
                    &segments,
                    context.uses,
                    current_module,
                    current_package,
                    context.user_effects,
                    context.companion_effect_access_targets,
                ) {
                    *effect = canonical;
                }
            }
        }
        Type::Unknown => {}
    }
}
