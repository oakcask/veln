use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn infer_private_signature_name_type(
    segments: &[String],
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &mut PrivateBindings,
    signatures: Option<&FunctionSignatureMap>,
    adts: &AdtRegistry,
    value_environment: Option<&crate::types::effect_call_resolution::EffectModuleValues<'_>>,
) -> PrivateExprInference {
    if let [name] = segments
        && let Some(index) = bindings.visible_index(name)
    {
        return private_local_value_type(index, expected, bindings, signatures, adts);
    }
    if let Some(outcome) = private_module_value_type(
        value_environment,
        segments,
        current_module,
        current_package,
        bindings,
    ) {
        return outcome;
    }
    if let Some(constructor) = private_nullary_constructor(
        segments,
        expected,
        current_module,
        current_package,
        uses,
        adts,
    ) {
        let args = expected
            .and_then(|expected| {
                unification::adt_args(expected, constructor.descriptor).map(<[Type]>::to_vec)
            })
            .unwrap_or_else(|| vec![Type::Unknown; constructor.descriptor.type_parameters.len()]);
        let ty = adt::refined_constructed_type_from_args(constructor, &args);
        let needs_constructor_context =
            adt::nullary_constructor_needs_context(&ty, expected.is_some(), constructor);
        return PrivateExprInference {
            ty,
            pending_types_checked: true,
            may_contribute: true,
            accepted: true,
            divisor_refused: false,
            selection_prefix_refusal: Default::default(),
            recovery_only: Default::default(),
            selected_constraints: None,
            awaiting_private_return: false,
            body_tail_prerequisites: None,
            needs_constructor_context,
        };
    }
    private_name_value_type(
        segments,
        expected,
        FunctionValueScope {
            module: current_module,
            package: current_package,
            uses,
            caller: bindings.caller(),
        },
        signatures,
        adts,
    )
}

fn private_module_value_type(
    environment: Option<&crate::types::effect_call_resolution::EffectModuleValues<'_>>,
    segments: &[String],
    current_module: Option<&str>,
    current_package: Option<&str>,
    bindings: &mut PrivateBindings,
) -> Option<PrivateExprInference> {
    match environment?.module_value_path_in_owner(segments, current_module, current_package) {
        crate::types::ModuleValueLookup::Available(value) => {
            bindings
                .match_refinements
                .register_module_value(segments, value);
            let ty = bindings
                .match_refinements
                .for_module_value(&value.identity())
                .map_or_else(
                    || value.ty().as_type().clone(),
                    |fact| private_refinement_presentation(value.ty(), fact),
                );
            Some(PrivateExprInference::successful(ty))
        }
        crate::types::ModuleValueLookup::Recovery(value) => Some(PrivateExprInference::successful(
            value.recovery_type().clone(),
        )),
        crate::types::ModuleValueLookup::Unavailable
        | crate::types::ModuleValueLookup::Ambiguous => {
            Some(PrivateExprInference::rejected(Type::Unknown))
        }
        crate::types::ModuleValueLookup::Missing => None,
    }
}

fn private_local_value_type(
    index: usize,
    expected: Option<&Type>,
    bindings: &mut PrivateBindings,
    signatures: Option<&FunctionSignatureMap>,
    adts: &AdtRegistry,
) -> PrivateExprInference {
    if let Some(function) = &bindings[index].generic_scheme {
        return private_function_value_type(
            function,
            expected,
            signatures,
            adts,
            true,
            bindings.caller(),
        );
    }
    let prerequisites = bindings[index].private_tail_prerequisites.clone();
    if bindings[index].awaiting_private_return {
        let ty = infer_private_local_name_type(
            index,
            expected,
            bindings,
            adts,
            signatures.map(|signatures| signatures.explicit_calls.as_ref()),
        );
        return pending_local_value_outcome(ty, &bindings[index])
            .with_tail_prerequisites(prerequisites);
    }
    let recovery = bindings[index].private_recovery_only.clone();
    let selected_constraints = bindings[index].private_selected_constraints.clone();
    let selection_prefix_refusal = bindings[index].selection_prefix_refusal.clone();
    let accepted = bindings[index].argument_refusal() == ValueRefusal::None;
    let ty = infer_private_local_name_type(
        index,
        expected,
        bindings,
        adts,
        signatures.map(|signatures| signatures.explicit_calls.as_ref()),
    );
    let mut outcome = PrivateExprInference::successful(ty);
    outcome.accepted = accepted;
    outcome.selected_constraints = selected_constraints.or_else(|| Some(recovery.clone()));
    outcome.recovery_only = recovery;
    outcome.selection_prefix_refusal = selection_prefix_refusal;
    outcome.with_tail_prerequisites(prerequisites)
}

fn pending_local_value_outcome(ty: Type, binding: &Binding) -> PrivateExprInference {
    let selected_constraints = binding
        .private_selected_constraints
        .clone()
        .filter(|fact| !fact.is_whole());
    PrivateExprInference {
        may_contribute: !ty.contains_unknown()
            && selected_constraints
                .as_ref()
                .is_none_or(|fact| !fact.has_recovery()),
        ty,
        selected_constraints,
        recovery_only: binding.private_recovery_only.clone(),
        selection_prefix_refusal: binding.selection_prefix_refusal.clone(),
        ..PrivateExprInference::awaiting_private_return()
    }
}

pub(super) fn private_nullary_constructor<'a>(
    segments: &[String],
    expected: Option<&Type>,
    current_module: Option<&str>,
    _current_package: Option<&str>,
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
        .filter(|constructor| constructor.variant.payload_fields.is_empty());
    expected_constructor.or_else(|| {
        match adts.nullary_constructor(segments, current_module, uses) {
            ConstructorLookup::Found(constructor) => Some(constructor),
            ConstructorLookup::Ambiguous => expected
                .and_then(|expected| {
                    adts.descriptor_for_type_prefer_module(expected, current_module)
                })
                .and_then(|descriptor| {
                    adts.constructor_for_descriptor(segments, descriptor, current_module, uses)
                })
                .filter(|constructor| constructor.variant.payload_fields.is_empty()),
            ConstructorLookup::Missing => None,
        }
    })
}

// Name lookup and recursive admission must use the same source caller scope.
struct FunctionValueScope<'a> {
    module: Option<&'a str>,
    package: Option<&'a str>,
    uses: &'a [UseDecl],
    caller: Option<&'a FunctionKey>,
}

fn private_name_value_type(
    segments: &[String],
    expected: Option<&Type>,
    scope: FunctionValueScope<'_>,
    signatures: Option<&FunctionSignatureMap>,
    adts: &AdtRegistry,
) -> PrivateExprInference {
    // A name denotes the callable value, not the result of invoking it.
    // Lexical bindings have already taken precedence in the name reader.
    signatures
        .and_then(|signatures| {
            private_call_site_declared_signature(
                segments,
                scope.module,
                scope.package,
                scope.uses,
                signatures,
            )
        })
        .map(|function| {
            private_function_value_type(function, expected, signatures, adts, false, scope.caller)
        })
        .unwrap_or_else(|| PrivateExprInference::rejected(Type::Unknown))
}

fn private_function_value_type(
    function: &FunctionSignature,
    expected: Option<&Type>,
    signatures: Option<&FunctionSignatureMap>,
    adts: &AdtRegistry,
    local_scheme: bool,
    caller: Option<&FunctionKey>,
) -> PrivateExprInference {
    let Some(signatures) = signatures else {
        return PrivateExprInference::successful(Type::Unknown);
    };
    let refusal = signatures.result_refusal(function);
    if refusal != ValueRefusal::None {
        return PrivateExprInference::rejected(function.ty()).with_rejected_result(refusal);
    }
    if signatures.explicit_calls.supports_inference(function) {
        return crate::call_resolution::generic::function_value_evidence(
            function,
            expected,
            adts,
            |arguments| {
                signatures
                    .explicit_calls
                    .recursive_arguments_accepted(caller, function, arguments)
            },
        )
        .map(|evidence| PrivateExprInference {
            ty: evidence.ty,
            pending_types_checked: true,
            may_contribute: true,
            accepted: evidence.selected,
            recovery_only: Default::default(),
            selected_constraints: None,
            divisor_refused: false,
            selection_prefix_refusal: Default::default(),
            awaiting_private_return: false,
            body_tail_prerequisites: None,
            needs_constructor_context: false,
        })
        .unwrap_or_else(|| PrivateExprInference::rejected(Type::Unknown));
    }
    let ty = function.ty();
    if !signatures.explicit_calls.supports_scheme(function) {
        return PrivateExprInference::successful(ty);
    }
    // A joint scheme can be retained by a transparent unannotated let, but
    // cannot select a monomorphic function value. Its recovery shape is not
    // admission evidence, even when no binder occurs in that shape. Declarations
    // still present their unchanged rigid callable outside such a selection,
    // matching the body checker rather than inventing fresh ordinary types.
    let selects_declaration = expected.is_some_and(|expected| {
        crate::call_resolution::generic::complete_function_context(expected)
            && crate::type_relations::is_assignable_with_registry(expected, &ty, adts)
    });
    let accepted = !local_scheme && function.alias_declaration.is_none() && !selects_declaration;
    PrivateExprInference {
        ty,
        pending_types_checked: true,
        may_contribute: accepted,
        accepted,
        recovery_only: Default::default(),
        selected_constraints: (!accepted)
            .then(|| crate::semantic_model::ResultRecovery::whole(true)),
        divisor_refused: false,
        selection_prefix_refusal: Default::default(),
        awaiting_private_return: false,
        body_tail_prerequisites: None,
        needs_constructor_context: false,
    }
}
