use std::collections::{BTreeSet, HashMap};

mod explicit_index;
mod function_values;
pub(crate) use crate::types::call_query_facts::{
    ExplicitCallShape, ExplicitCallType, ExplicitCallTypes,
};
mod inference;
pub(crate) use function_values::*;
pub(crate) use inference::*;

use super::*;
use crate::semantic_model::{GenericCallInstance, GroundArguments, GroundType};
use crate::types::TypeParameterIdentityContext;
use veln_ast::Function;
use veln_diagnostics::{JsonValue, source_span_to_json};

// Substitution keys are declaration-owned identities, never source spellings.
// This operation owns its result and cannot mutate a reusable signature.
pub(crate) fn instantiate(function: &FunctionSignature, arguments: &[Type]) -> (TypeArgs, Type) {
    instantiate_arguments(function, arguments.iter())
}

pub(crate) struct FixedRefusedResult<'a> {
    pub(crate) selection_type: Option<&'a Type>,
    pub(crate) operand_type: Option<&'a Type>,
}

// Only a concrete written result, independent of ordinary type arguments,
// can supply a diagnostic shape after invocation failed. Patterns and local
// callable selections need the exact written shape, not a contextual type.
pub(crate) fn fixed_refused_result_type<'a>(
    function: &'a FunctionSignature,
    adts: &crate::adt::registry::AdtRegistry,
) -> Option<FixedRefusedResult<'a>> {
    let result = &function.return_type;
    if *result == Type::int() {
        return Some(FixedRefusedResult {
            selection_type: None,
            operand_type: Some(result),
        });
    }
    let (has_int_path, needs_exact_selection) = written_result_paths(result, adts);
    if !has_int_path && !needs_exact_selection {
        return None;
    }
    let written = fixed_written_result_type(function)?;
    Some(FixedRefusedResult {
        selection_type: needs_exact_selection.then_some(written),
        operand_type: has_int_path.then_some(written),
    })
}

// Scalar evidence can follow fields and compiler Result's success type. Exact
// selection is also needed for callable results and for nominal types at the
// end of any such path, where a pattern must check the owner and possible tags.
fn written_result_paths(result: &Type, adts: &crate::adt::registry::AdtRegistry) -> (bool, bool) {
    let mut selectable = vec![(result, false)];
    let mut has_int_path = false;
    let mut needs_exact_selection = false;
    while let Some((ty, through_callable)) = selectable.pop() {
        if *ty == Type::int() {
            has_int_path = true;
            needs_exact_selection |= through_callable;
        } else if let Type::Record(fields) = ty {
            selectable.extend(fields.iter().map(|(_, field)| (field, through_callable)));
        } else if let Some((success, _)) = crate::adt::type_operations::propagation_result_parts(ty)
        {
            needs_exact_selection = true;
            selectable.push((success, through_callable));
        } else if let Type::Function { return_type, .. } = ty {
            selectable.push((return_type, true));
        } else if adts.descriptor_for_type(ty).is_some() {
            // Do not expand ADT definitions, which may be recursive. Selection
            // validates a specific pattern against this exact type later.
            needs_exact_selection = true;
        }
        if has_int_path && needs_exact_selection {
            break;
        }
    }
    (has_int_path, needs_exact_selection)
}

fn fixed_written_result_type(function: &FunctionSignature) -> Option<&Type> {
    let parameters: std::collections::HashSet<_> = function
        .type_parameters
        .iter()
        .map(|parameter| parameter.identity.as_str())
        .collect();
    let result = &function.return_type;
    crate::semantic_model::type_is_ground_without_parameters(result, |id| parameters.contains(id))
        .then_some(result)
}

fn instantiate_arguments<'a>(
    function: &FunctionSignature,
    arguments: impl Iterator<Item = &'a Type>,
) -> (TypeArgs, Type) {
    let substitutions = function
        .type_parameters
        .iter()
        .zip(arguments)
        .map(|(parameter, argument)| (parameter.identity.as_str(), argument))
        .collect::<HashMap<_, _>>();
    (
        function
            .params
            .iter()
            .map(|ty| substitute(ty, &substitutions))
            .collect(),
        substitute(&function.return_type, &substitutions),
    )
}

fn substitute(ty: &Type, substitutions: &HashMap<&str, &Type>) -> Type {
    if let Type::Named { identity, args, .. } = ty
        && args.is_empty()
        && let Some(replacement) = substitutions.get(identity.as_ref())
    {
        return (*replacement).clone();
    }
    ty.map_structure(
        &mut |child| substitute(child, substitutions),
        &mut |alternatives| substitute_unresolved_alternatives(alternatives, substitutions),
    )
}

fn substitute_unresolved_alternatives(
    alternatives: &[(String, Vec<Type>, String)],
    substitutions: &HashMap<&str, &Type>,
) -> Vec<(String, Vec<Type>, String)> {
    alternatives
        .iter()
        .map(|(name, args, reason)| {
            (
                name.clone(),
                args.iter()
                    .map(|ty| substitute(ty, substitutions))
                    .collect(),
                reason.clone(),
            )
        })
        .collect()
}

impl GenericCallInstance {
    pub(crate) fn core_signature(&self) -> CoreCallSignature {
        CoreCallSignature {
            target: match self.lowering {
                crate::types::signatures::FunctionLowering::Declared => {
                    core_target_from_signature_name(&self.target_name)
                }
                crate::types::signatures::FunctionLowering::PreludeBuiltin => {
                    CoreCallTarget::PreludeBuiltin(self.target_name.clone())
                }
            },
            params: self.params.iter().map(core_type).collect(),
            variadic: None,
            return_type: core_type(&self.result),
            callsite: self.callsite,
        }
    }
}

pub(crate) fn direct_function<'a>(
    callee: &Expr,
    caller: &'a Function,
    environment: &'a TypeEnvironment,
) -> Option<&'a FunctionSignature> {
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        return None;
    };
    resolve_generic_function(segments, caller, environment)
}

fn resolve_generic_function<'a>(
    segments: &[String],
    caller: &'a Function,
    environment: &'a TypeEnvironment,
) -> Option<&'a FunctionSignature> {
    resolve_function(
        segments,
        CallResolutionContext {
            environment,
            current_module: caller.module_name.as_deref(),
            current_package: caller.package_name.as_deref(),
        },
    )
    .or_else(|| {
        // An ambiguous source import must not become a standard fallback.
        if let [name] = segments
            && !matches!(
                environment.unqualified_function_in_owner(
                    name,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref()
                ),
                crate::types::signatures::FunctionLookup::Missing
            )
        {
            return None;
        }
        crate::prelude::source_less_scheme(segments, caller.package_name.as_deref())
    })
}

pub(crate) fn constraint_templates(function: &FunctionSignature) -> (TypeArgs, Type) {
    let parameters = (0..function.type_parameters.len())
        .map(Type::InferenceSlot)
        .collect::<Vec<_>>();
    instantiate(function, &parameters)
}

pub(crate) fn explicit_function<'a>(
    callee: &Expr,
    caller: &'a Function,
    environment: &'a TypeEnvironment,
) -> Option<&'a FunctionSignature> {
    let ExprKind::TypeApply { callee: base, .. } = &callee.kind else {
        return None;
    };
    let ExprKind::NamePath { segments, .. } = &base.kind else {
        return None;
    };
    resolve_generic_function(segments, caller, environment)
}

pub(crate) fn in_direct_scope(function: &FunctionSignature, environment: &TypeEnvironment) -> bool {
    // Resolution has already selected the visible declaration through the caller's
    // imports, including source-loaded dependencies. Instantiate that owner; never
    // select a namesake or change declaration-owned binder identities here.
    (environment.supports_ordinary_generic_call(function)
        || function.lowering == crate::types::signatures::FunctionLowering::PreludeBuiltin)
        && function.variadic.is_none()
        && crate::effect_rows::call_bound_effect_row(
            &function.params,
            None,
            &function.return_type,
            &function.effects,
        )
        .is_none()
}

// Keeping a scheme does not grant ordinary inference or monotype selection.
// Joint local and public aliases use the same explicit instance boundary as
// their source-loaded declarations, retaining the original owner and binders.
pub(crate) fn in_local_scheme_scope(
    function: &FunctionSignature,
    environment: &TypeEnvironment,
) -> bool {
    in_direct_scope(function, environment)
        || (environment
            .explicit_generic_effect_binder(function)
            .is_some()
            && in_explicit_direct_scope(function, environment))
}

pub(crate) fn in_explicit_direct_scope(
    function: &FunctionSignature,
    environment: &TypeEnvironment,
) -> bool {
    (environment.supports_explicit_generic_call(function)
        || function.lowering == crate::types::signatures::FunctionLowering::PreludeBuiltin)
        && function.variadic.is_none()
}

pub(crate) fn explicit_arguments(
    callee: &Expr,
    caller: &Function,
    environment: &TypeEnvironment,
) -> Option<Vec<Type>> {
    let ExprKind::TypeApply {
        type_args,
        type_arg_paths,
        type_arg_refinements,
        ..
    } = &callee.kind
    else {
        return None;
    };
    let context = TypeParameterIdentityContext::for_function(caller);
    type_args
        .iter()
        .zip(type_arg_paths)
        .zip(type_arg_refinements)
        .map(|((argument, paths), refinements)| {
            let ty = parse_type_annotation(argument).ok()?;
            // Refinement bases are separate from ordinary type paths. A parsed
            // recovery shape must not be indexed as an accepted substitution.
            if !environment.annotation_is_accepted(&ty, refinements, paths, caller, &context) {
                return None;
            }
            Some(
                environment.canonicalize_type_annotation_in_owner_with_context(
                    ty,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                    &context,
                ),
            )
        })
        .collect()
}

// Keep semantic and checked-lowering failures tied to the resolved owner.
pub(crate) fn declaration_note(function: &FunctionSignature) -> JsonValue {
    let function = function.declaration();
    JsonValue::object([
        ("kind", JsonValue::string("generic_declaration")),
        (
            "message",
            JsonValue::string(format!(
                "Function `{}` declares {} ordinary type parameter(s).",
                function.name,
                function.type_parameters.len()
            )),
        ),
        ("span", source_span_to_json(&function.span)),
    ])
}

pub(crate) fn call_origin(function: &FunctionSignature) -> CallOrigin {
    let declaration = function.declaration();
    CallOrigin {
        #[cfg(feature = "typing-oracle")]
        runtime_declaration: false,
        #[cfg(feature = "typing-oracle")]
        declaration_package: declaration.package_name.clone(),
        #[cfg(feature = "typing-oracle")]
        fixed_alias: None,
        #[cfg(feature = "typing-oracle")]
        schema_callable: None,
        node_id: declaration.node_id,
        span: declaration.span.clone(),
        declaration_span: Some(declaration.span.clone()),
        symbol: declaration.name.clone(),
        effects: function.effects.clone(),
        refused_divisor_return: function.refused_divisor_return,
        schema_encode: false,
    }
}

// A silent query for a complete explicit instance. Both semantic queries and
// checked lowering use the same scope, arity, identity and substitution rules.
pub(crate) fn type_signature(
    callee: &Expr,
    caller: &Function,
    environment: &TypeEnvironment,
) -> Option<TypeCallSignature> {
    let (function, params, result) = instantiated_signature(callee, caller, environment)?;
    Some(TypeCallSignature {
        params: params.into_type_args(),
        variadic: None,
        return_type: result.into_type(),
        origin: call_origin(function),
    })
}

fn instantiated_signature<'a>(
    callee: &Expr,
    caller: &'a Function,
    environment: &'a TypeEnvironment,
) -> Option<(&'a FunctionSignature, GroundArguments, GroundType)> {
    let function = explicit_function(callee, caller, environment)?;
    let (params, result) = instance_types(function, callee, caller, environment)?;
    Some((function, params, result))
}

fn instance_types(
    function: &FunctionSignature,
    callee: &Expr,
    caller: &Function,
    environment: &TypeEnvironment,
) -> Option<(GroundArguments, GroundType)> {
    let ExprKind::TypeApply { type_args, .. } = &callee.kind else {
        return None;
    };
    if !accepts_complete_explicit_instance(function, type_args.len(), environment) {
        return None;
    }
    let arguments = explicit_arguments(callee, caller, environment)?;
    let (params, result) = instantiate(function, &arguments);
    Some((
        GroundArguments::try_from(params).ok()?,
        GroundType::try_from(result).ok()?,
    ))
}

// Silent queries and the pre-inference index admit the same complete signature.
// Diagnostic-producing body checking retains its own validation and recovery.
fn accepts_complete_explicit_instance(
    function: &FunctionSignature,
    argument_count: usize,
    environment: &TypeEnvironment,
) -> bool {
    in_explicit_direct_scope(function, environment)
        && !function.type_parameters.is_empty()
        && argument_count == function.type_parameters.len()
}

pub(crate) const EXPLICIT_CALL_ROW: &str = "$explicit_call_row";

fn explicit_row_renaming(
    function: &FunctionSignature,
    environment: &TypeEnvironment,
) -> crate::effect_rows::EffectRowSubstitutions {
    row_renaming(
        environment
            .explicit_generic_effect_binder(function)
            .map(|binder| binder.name.as_str()),
    )
}

fn row_renaming(binder: Option<&str>) -> crate::effect_rows::EffectRowSubstitutions {
    binder
        .map(|name| vec![(name.to_owned(), vec![format!("...{EXPLICIT_CALL_ROW}")])])
        .unwrap_or_default()
}

pub(crate) fn explicit_call_origin(
    function: &FunctionSignature,
    environment: &TypeEnvironment,
) -> CallOrigin {
    let mut origin = call_origin(function);
    origin.effects = crate::effect_rows::instantiate_effect_rows(
        &origin.effects,
        &explicit_row_renaming(function, environment),
    );
    origin
}

// Rename only the declaration-bound row before inserting caller types. A fixed
// ordinary argument may itself contain a rigid row, even one with the same source
// spelling as the callee binder. That row must never become call-bound.
pub(crate) fn explicit_instance(
    function: &FunctionSignature,
    arguments: &[Type],
    environment: &TypeEnvironment,
) -> ExplicitCallShape {
    explicit_instance_with_row(
        function,
        arguments,
        environment
            .explicit_generic_effect_binder(function)
            .map(|binder| binder.name.as_str()),
    )
}

fn explicit_instance_with_row(
    function: &FunctionSignature,
    arguments: &[Type],
    binder: Option<&str>,
) -> ExplicitCallShape {
    explicit_instance_from_arguments(function, arguments.iter(), binder)
}

fn explicit_instance_from_arguments<'a>(
    function: &FunctionSignature,
    arguments: impl Iterator<Item = &'a Type>,
    binder: Option<&str>,
) -> ExplicitCallShape {
    use crate::effect_rows::instantiate_effect_rows_in_type;
    if binder.is_none() {
        let (params, result) = instantiate_arguments(function, arguments);
        return ExplicitCallShape {
            target_name: function.target_name.clone(),
            params,
            result,
            call_bound_row: None,
            recursive_instance_accepted: true,
        };
    }
    let call_bound_row = Some(EXPLICIT_CALL_ROW.to_string());
    let rows = row_renaming(binder);
    let substitutions = function
        .type_parameters
        .iter()
        .zip(arguments)
        .map(|(parameter, argument)| (parameter.identity.as_str(), argument))
        .collect::<HashMap<_, _>>();
    ExplicitCallShape {
        target_name: function.target_name.clone(),
        params: function
            .params
            .iter()
            .map(|param| {
                substitute(
                    &instantiate_effect_rows_in_type(param, &rows),
                    &substitutions,
                )
            })
            .collect(),
        result: substitute(
            &instantiate_effect_rows_in_type(&function.return_type, &rows),
            &substitutions,
        ),
        call_bound_row,
        recursive_instance_accepted: true,
    }
}

// Report the first changing ordinary argument. Both diagnostic-producing body
// checks and read-only admission use declaration-owned rigid identities.
pub(crate) fn changing_recursive_argument(
    arguments: &[Type],
    caller_identities: &[String],
) -> Option<usize> {
    changing_recursive_argument_iter(arguments.iter(), caller_identities)
}

fn changing_recursive_argument_iter<'a>(
    arguments: impl Iterator<Item = &'a Type>,
    caller_identities: &[String],
) -> Option<usize> {
    arguments.enumerate().find_map(|(index, argument)| {
        (!caller_identities.get(index).is_some_and(|parameter| {
            matches!(argument,
            Type::Named { identity, args, .. } if args.is_empty() && identity.as_ref() == parameter)
        }))
        .then_some(index)
    })
}

#[cfg(test)]
mod explicit_index_tests;
#[cfg(test)]
mod inference_tests;
#[cfg(test)]
pub(crate) mod inference_work;
#[cfg(test)]
mod substitution_tests;

#[cfg(feature = "typing-oracle")]
pub(crate) fn oracle_substitute(ty: &Type, identity: &str, argument: &Type) -> Type {
    substitute(ty, &HashMap::from([(identity, argument)]))
}
