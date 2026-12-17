use super::*;
use crate::types::TypeParameterIdentityContext;

pub(crate) fn private_expected_can_constrain(ty: &Type) -> bool {
    if !ty.contains_unknown() {
        return true;
    }
    matches!(
        ty,
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } if !variadic.as_deref().is_some_and(Type::contains_unknown)
            && (params.iter().any(|param| !param.contains_unknown())
            || !return_type.contains_unknown()
            || variadic.as_deref().is_some_and(|ty| !ty.contains_unknown()))
    )
}

pub(crate) fn private_call_site_non_target_params(
    segments: &[String],
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) -> Vec<Type> {
    if let Some(constructor) = private_payload_constructor(
        segments,
        expected,
        context.current_module,
        context.constraints.uses,
        context.constraints.adts,
    ) {
        return private_constructor_non_target_params(constructor, expected);
    }
    if let Some(signature) = private_call_site_declared_signature(
        segments,
        context.current_module,
        context.current_package,
        context.constraints.uses,
        context.constraints.signatures_by_path,
    )
    .filter(|signature| {
        context.current_module == Some("std::prelude")
            || signature.module_name.as_deref() != Some("std::prelude")
    }) {
        return signature.params.to_vec();
    }
    private_prelude_non_target_params(segments, args, expected, context).unwrap_or_default()
}

pub(super) fn private_payload_constructor<'a>(
    segments: &[String],
    expected: Option<&Type>,
    current_module: Option<&str>,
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
        .filter(|constructor| !constructor.variant.payload_fields.is_empty());
    let ordinary_constructor = match adts.constructor(segments, current_module, uses) {
        ConstructorLookup::Found(constructor) => Some(constructor),
        ConstructorLookup::Ambiguous | ConstructorLookup::Missing => None,
    };
    expected_constructor.or(ordinary_constructor)
}

fn private_constructor_non_target_params(
    constructor: AdtConstructor<'_>,
    expected: Option<&Type>,
) -> Vec<Type> {
    expected
        .and_then(|expected| unification::adt_args(expected, constructor.descriptor))
        .map(|_| {
            constructor
                .variant
                .payload_fields
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    expected
                        .and_then(|expected| adt::payload_type(expected, constructor, index))
                        .filter(|ty| !ty.contains_unknown())
                        .unwrap_or(Type::Unknown)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn private_prelude_non_target_params(
    segments: &[String],
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) -> Option<Vec<Type>> {
    private_prelude_constraint_name(
        segments,
        context.current_module,
        context.current_package,
        context.constraints.function_by_path,
    )
    .and_then(|name| {
        let input_type = private_prelude_input_arg(args, name).map(|arg| {
            infer_private_signature_expr_type(
                arg,
                None,
                context.current_module,
                context.current_package,
                context.constraints.uses,
                context.bindings,
                context.constraints.returns_by_path,
                context.constraints.adts,
            )
        });
        let mut params =
            crate::prelude::prelude_signature_with_input(name, expected, input_type.as_ref())
                .map(|(params, _)| params)?;
        if name == "vec_try_map_with" {
            let context_type = args.first().map(|arg| {
                infer_private_signature_expr_type(
                    arg,
                    None,
                    context.current_module,
                    context.current_package,
                    context.constraints.uses,
                    context.bindings,
                    context.constraints.returns_by_path,
                    context.constraints.adts,
                )
            });
            apply_vec_try_map_with_context_param(&mut params, context_type);
        }
        Some(params)
    })
}

pub(crate) fn private_prelude_input_arg<'a>(
    args: &'a [Expr],
    helper_name: &str,
) -> Option<&'a Expr> {
    match helper_name {
        "vec_try_map_with" | "dict_map_with" | "dict_filter_with" | "dict_fold_with"
        | "dict_try_map_with" => args.get(1),
        _ => args.first(),
    }
}

pub(crate) fn collect_private_function_value_constraints(
    segments: &[String],
    expected: Option<&Type>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    let expected = expected.filter(|ty| private_expected_can_constrain(ty));
    let Some(Type::Function {
        params,
        variadic,
        return_type,
        ..
    }) = expected
    else {
        return;
    };
    let Some(target_key) = private_function_value_target(segments, context) else {
        return;
    };
    if context.caller_key == Some(&target_key) {
        return;
    }
    let Some(target_function) = context.constraints.function_by_path.get(&target_key) else {
        return;
    };
    let Some((omitted_params, omitted_return)) =
        context.constraints.omitted_private_slots.get(&target_key)
    else {
        return;
    };
    for (index, param) in params.iter().enumerate() {
        if omitted_params.get(index).copied().unwrap_or(false) && !param.contains_unknown() {
            update_private_signature_param(
                context.constraints.functions,
                &target_key,
                index,
                param.clone(),
                context.constraints.changed,
            );
        }
    }
    constrain_private_function_value_variadic(
        variadic.as_deref(),
        target_function,
        omitted_params,
        &target_key,
        context,
    );
    if *omitted_return && !return_type.contains_unknown() {
        update_private_signature_return_from_function_value(
            context.constraints.functions,
            &target_key,
            return_type.as_ref().clone(),
            context.constraints.changed,
            context.constraints.adts,
        );
    }
}

pub(crate) fn private_function_value_target(
    segments: &[String],
    context: &PrivateCallSiteExprContext<'_, '_>,
) -> Option<FunctionKey> {
    let [name] = segments else {
        return None;
    };
    if let Some(binding) = context
        .bindings
        .iter()
        .rev()
        .find(|binding| binding.name == *name)
    {
        return binding.private_function_value.clone();
    }
    Some((
        context.current_package.map(str::to_string),
        context.current_module.map(str::to_string),
        name.clone(),
    ))
}

pub(crate) fn private_call_site_declared_signature<'a>(
    segments: &[String],
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    signatures_by_path: &'a FunctionSignatureMap,
) -> Option<&'a FunctionSignature> {
    private_call_site_function_lookup(
        segments,
        current_module,
        current_package,
        uses,
        signatures_by_path,
    )
    .found()
}

pub(super) fn private_call_site_function_lookup<'a>(
    segments: &[String],
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    signatures_by_path: &'a FunctionSignatureMap,
) -> crate::types::signatures::FunctionLookup<'a> {
    use crate::types::signatures::FunctionLookup;
    let selected = match segments {
        [name] => private_bare_function_lookup(
            name,
            current_module,
            current_package,
            uses,
            signatures_by_path,
        ),
        [_, .., name] => imported_use_for_path_in_owner(
            uses,
            &segments[..segments.len() - 1],
            current_module,
            current_package,
        )
        .and_then(|use_decl| {
            signatures_by_path.get(&(
                use_decl.resolved_target().package,
                Some(use_decl.name.clone()),
                name.clone(),
            ))
        })
        .filter(|signature| signature.visibility == Visibility::Public)
        .map_or(FunctionLookup::Missing, FunctionLookup::Found),
        _ => FunctionLookup::Missing,
    };
    if let Some(reads) = &signatures_by_path.body_return_reads
        && let FunctionLookup::Found(signature) = selected
    {
        reads.record(signature.declaration());
    }
    selected
}

// Bare names prefer the current owner, then select unambiguous public imports.
fn private_bare_function_lookup<'a>(
    name: &str,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    signatures_by_path: &'a FunctionSignatureMap,
) -> crate::types::signatures::FunctionLookup<'a> {
    use crate::types::signatures::FunctionLookup;
    if let Some(local) = signatures_by_path.get(&(
        current_package.map(str::to_string),
        current_module.map(str::to_string),
        name.to_owned(),
    )) {
        return FunctionLookup::Found(local);
    }
    let mut selected: Option<&FunctionSignature> = None;
    for import in uses.iter().filter(|import| {
        crate::name_recovery::use_decl_contributes_bare_exports(import)
            && import.module_name.as_deref() == current_module
            && import.importing_package.as_deref() == current_package
    }) {
        let Some(signature) = signatures_by_path
            .get(&(
                import.resolved_target().package,
                Some(import.name.to_owned()),
                name.to_owned(),
            ))
            .filter(|signature| signature.visibility == Visibility::Public)
        else {
            continue;
        };
        if selected.is_some_and(|previous| !std::ptr::eq(previous, signature)) {
            return FunctionLookup::Ambiguous;
        }
        selected = Some(signature);
    }
    if selected.is_some_and(|signature| signature.module_name.as_deref() != Some("std::prelude"))
        && crate::source_less_lookup::prelude_symbol(name).is_some()
    {
        return FunctionLookup::Ambiguous;
    }
    selected.map_or(FunctionLookup::Missing, FunctionLookup::Found)
}

pub(crate) fn parameter_annotation_is_omitted(param: &veln_ast::Param) -> bool {
    param
        .ty
        .as_deref()
        .is_none_or(|annotation| param.is_variadic && annotation.is_empty())
}

pub(crate) fn private_name_path_target(
    segments: &[String],
    current_module: Option<&str>,
    current_package: Option<&str>,
    function_by_path: &FunctionAstMap<'_>,
) -> Option<FunctionKey> {
    let [name] = segments else {
        return None;
    };
    let key = (
        current_package.map(str::to_string),
        current_module.map(str::to_string),
        name.clone(),
    );
    let function = function_by_path.get(&key)?;
    (function.kind == FunctionKind::Function && function.visibility == Visibility::Private)
        .then_some(key)
}

pub(crate) fn private_same_module_call_target(
    callee: &Expr,
    current_module: Option<&str>,
    current_package: Option<&str>,
    function_by_path: &FunctionAstMap<'_>,
) -> Option<FunctionKey> {
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        return None;
    };
    private_name_path_target(segments, current_module, current_package, function_by_path)
}

pub(crate) fn update_private_signature_param(
    functions: &mut [FunctionSignature],
    key: &FunctionKey,
    index: usize,
    inferred: Type,
    changed: &mut bool,
) {
    let Some(signature) = private_signature_mut(functions, key) else {
        return;
    };
    if private_signature_contribution_has_foreign_type_parameter(
        &inferred,
        &signature.type_parameters,
    ) {
        return;
    }
    let Some(current) = signature.params.get_mut(index) else {
        return;
    };
    update_unknown_private_signature_type(current, inferred, changed);
}

pub(crate) fn update_private_signature_variadic(
    functions: &mut [FunctionSignature],
    key: &FunctionKey,
    inferred: Type,
    changed: &mut bool,
) {
    let Some(signature) = private_signature_mut(functions, key) else {
        return;
    };
    if private_signature_contribution_has_foreign_type_parameter(
        &inferred,
        &signature.type_parameters,
    ) {
        return;
    }
    let Some(current) = signature.variadic.as_mut() else {
        return;
    };
    update_unknown_private_signature_type(current, inferred, changed);
}

pub(crate) fn update_private_signature_return(
    functions: &mut [FunctionSignature],
    key: &FunctionKey,
    inferred: Type,
    changed: &mut bool,
) {
    let Some(signature) = private_signature_mut(functions, key) else {
        return;
    };
    if signature.refused_divisor_return
        || private_signature_contribution_has_foreign_type_parameter(
            &inferred,
            &signature.type_parameters,
        )
    {
        return;
    }
    update_unknown_private_signature_type(&mut signature.return_type, inferred, changed);
}

fn update_private_signature_return_from_function_value(
    functions: &mut [FunctionSignature],
    key: &FunctionKey,
    inferred: Type,
    changed: &mut bool,
    adts: &AdtRegistry,
) {
    let Some(signature) = private_signature_mut(functions, key) else {
        return;
    };
    if private_signature_contribution_has_foreign_type_parameter(
        &inferred,
        &signature.type_parameters,
    ) {
        return;
    }
    if signature.refused_divisor_return {
        return;
    }
    if matches!(signature.return_type, Type::VariantRefinement { .. })
        && matches!(inferred, Type::Named { .. })
        && crate::type_relations::is_assignable_with_registry(
            &inferred,
            &signature.return_type,
            adts,
        )
    {
        signature.return_type = inferred;
        *changed = true;
        return;
    }
    update_unknown_private_signature_type(&mut signature.return_type, inferred, changed);
}

fn private_signature_mut<'a>(
    functions: &'a mut [FunctionSignature],
    key: &FunctionKey,
) -> Option<&'a mut FunctionSignature> {
    functions.iter_mut().find(|function| {
        function.package_name == key.0 && function.module_name == key.1 && function.name == key.2
    })
}

fn update_unknown_private_signature_type(current: &mut Type, inferred: Type, changed: &mut bool) {
    if current.contains_unknown() {
        *current = inferred;
        *changed = true;
    }
}

pub(crate) fn private_signature_contribution_has_foreign_type_parameter(
    ty: &Type,
    allowed: &[crate::types::signatures::FunctionTypeParameter],
) -> bool {
    match ty {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => false,
        Type::Unknown => false,
        Type::Named { identity, args, .. } | Type::VariantRefinement { identity, args, .. } => {
            (TypeParameterIdentityContext::is_identity(identity)
                && !allowed
                    .iter()
                    .any(|parameter| parameter.identity == identity.as_ref()))
                || args.iter().any(|ty| {
                    private_signature_contribution_has_foreign_type_parameter(ty, allowed)
                })
        }
        Type::Record(fields) => fields
            .iter()
            .any(|(_, ty)| private_signature_contribution_has_foreign_type_parameter(ty, allowed)),
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } => {
            params
                .iter()
                .any(|ty| private_signature_contribution_has_foreign_type_parameter(ty, allowed))
                || variadic.as_deref().is_some_and(|ty| {
                    private_signature_contribution_has_foreign_type_parameter(ty, allowed)
                })
                || private_signature_contribution_has_foreign_type_parameter(return_type, allowed)
        }
    }
}

fn constrain_private_function_value_variadic(
    variadic: Option<&Type>,
    target_function: &Function,
    omitted_params: &[bool],
    target_key: &FunctionKey,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    if let Some(variadic) = variadic.filter(|ty| !ty.contains_unknown())
        && let Some(index) = target_function
            .params
            .iter()
            .position(|param| param.is_variadic && parameter_annotation_is_omitted(param))
        && omitted_params.get(index).copied().unwrap_or(false)
    {
        update_private_signature_variadic(
            context.constraints.functions,
            target_key,
            variadic.clone(),
            context.constraints.changed,
        );
    }
}
