use super::*;
use crate::adt::registry::AdtRegistry;
use crate::aggregate_type_join::GenericTypeConstraints;
use crate::semantic_model::GenericFunctionValueInstance;

pub(crate) enum FunctionValueFailure {
    Ambiguous,
    Incompatible,
}

// Select one monotype without changing the declaration or any local facts.
// Treating the entire callable as a result constraint preserves function-input
// polarity, nested ADT variance, and the existing bounded join/meet rules.
pub(crate) fn function_value_instance(
    function: &FunctionSignature,
    expected: &Type,
    adts: &AdtRegistry,
) -> Result<GenericFunctionValueInstance, FunctionValueFailure> {
    let (params, result) = constraint_templates(function);
    let template = Type::Function {
        params,
        variadic: None,
        return_type: Box::new(result),
        effects: function.effects.clone(),
    };
    let mut constraints = GenericTypeConstraints::new(function.type_parameters.len());
    constraints.contribute(&template, expected, None, adts);
    let arguments = constraints
        .solve(adts)
        .map_err(|_| FunctionValueFailure::Incompatible)?;
    let (params, result) = instantiate(function, &arguments);
    let ty = Type::Function {
        params,
        variadic: None,
        return_type: Box::new(result),
        effects: function.effects.clone(),
    };
    if !crate::type_relations::is_assignable_with_registry(expected, &ty, adts) {
        return Err(FunctionValueFailure::Incompatible);
    }
    if arguments.iter().any(Type::contains_unknown) {
        return Err(FunctionValueFailure::Ambiguous);
    }
    let instance = GenericFunctionValueInstance {
        target_name: function.target_name.clone(),
        ordinary_arguments: crate::semantic_model::GroundArguments::try_from(arguments)
            .map_err(|_| FunctionValueFailure::Ambiguous)?,
        ty: crate::semantic_model::GroundType::try_from(ty)
            .map_err(|_| FunctionValueFailure::Ambiguous)?,
        callsite: function.callsite,
    };
    Ok(instance)
}

pub(crate) fn complete_function_context(expected: &Type) -> bool {
    let Type::Function {
        params,
        variadic,
        return_type,
        effects,
    } = expected
    else {
        return false;
    };
    !expected.contains_unknown()
        && crate::effect_rows::call_bound_effect_row(
            params,
            variadic.as_deref(),
            return_type,
            effects,
        )
        .is_none()
}

// In a read-only inference query an unselected scheme supplies only its
// binder-free shape, never its rigid declaration parameters. Holes keep an
// enclosing aggregate pending until siblings supply a complete monotype.
// This is evidence for inference, not a publishable function-value instance.
pub(crate) fn function_value_inference_type(
    function: &FunctionSignature,
    expected: Option<&Type>,
    adts: &AdtRegistry,
) -> Option<Type> {
    function_value_evidence(function, expected, adts, |_| true).map(|evidence| evidence.ty)
}

// A shape can contribute constraints before a complete monotype is known, but
// cannot certify argument admission, invocation effects, or local completion.
// All admission queries consume this status rather than treating Some as success.
pub(crate) struct FunctionValueEvidence {
    pub(crate) ty: Type,
    pub(crate) selected: bool,
}

pub(crate) fn function_value_evidence(
    function: &FunctionSignature,
    expected: Option<&Type>,
    adts: &AdtRegistry,
    admit: impl FnOnce(&[Type]) -> bool,
) -> Option<FunctionValueEvidence> {
    if let Some(expected) = expected.filter(|expected| complete_function_context(expected)) {
        return function_value_instance(function, expected, adts)
            .ok()
            .map(|instance| {
                let selected = admit(&instance.ordinary_arguments);
                FunctionValueEvidence {
                    ty: instance.ty.into_type(),
                    selected,
                }
            });
    }
    let (params, result) = instantiate(
        function,
        &vec![Type::Unknown; function.type_parameters.len()],
    );
    let shape = Type::Function {
        params,
        variadic: None,
        return_type: Box::new(result),
        effects: function.effects.clone(),
    };
    // A concrete shape with ordinary binders means those binders are unused.
    // No future context can select them; do not let the shape look accepted.
    (function.type_parameters.is_empty() || shape.contains_unknown()).then_some(
        FunctionValueEvidence {
            ty: shape,
            selected: false,
        },
    )
}
