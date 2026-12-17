use super::*;
use crate::type_syntax::parse_type_or_unknown;

pub(super) fn function_recovery_facts(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
) -> RecoveryFacts {
    let mut facts = RecoveryFacts::default();
    for function in &module.functions {
        if let Some(signature) = invalid_function_recovery_signature(module, function, environment)
        {
            facts.record_function(signature);
        }
    }
    let no_access_targets = BTreeMap::new();
    for alias in module
        .aliases
        .iter()
        .filter(|alias| alias.kind == PublicAliasKind::Function)
    {
        if let Some(signature) = invalid_alias_recovery_signature(
            module,
            alias,
            &environment.functions,
            &no_access_targets,
        ) {
            facts.record_function(signature);
        }
    }
    facts
}

fn invalid_function_recovery_signature(
    module: &SurfaceModule,
    function: &Function,
    environment: &TypeEnvironment,
) -> Option<FunctionSignature> {
    let name = function.name.as_ref()?;
    if function.kind != FunctionKind::Function
        || !module_has_invalid_name(module, veln_ast::NameClass::Function, name, &function.span)
    {
        return None;
    }
    let (params, variadic) = function_signature_params(function);
    let mut signature = FunctionSignature {
        alias_declaration: None,
        refused_divisor_return: false,
        lowering: crate::types::signatures::FunctionLowering::Declared,
        name: name.clone(),
        target_name: name.clone(),
        module_name: function.module_name.clone(),
        package_name: function.package_name.clone(),
        visibility: function.visibility,
        type_parameters: TypeParameterIdentityContext::function_parameters(function),
        params: params.into(),
        variadic,
        return_type: parse_type_or_unknown(function.return_type.as_deref()),
        effects: function.effects.clone().unwrap_or_default(),
        callsite: function.callsite.is_some(),
        node_id: function.node_id,
        span: function.span.clone(),
    };
    if quarantine::function_has_invalid_variant_refinement(module, function, environment) {
        signature.params.fill(Type::Unknown);
        if let Some(variadic) = &mut signature.variadic {
            *variadic = Type::Unknown;
        }
        signature.return_type = Type::Unknown;
    }
    Some(signature)
}

fn invalid_alias_recovery_signature(
    module: &SurfaceModule,
    alias: &PublicAlias,
    functions: &[FunctionSignature],
    access_targets: &BTreeMap<String, String>,
) -> Option<FunctionSignature> {
    let name = alias.name.as_ref()?;
    if !module_has_invalid_name(module, veln_ast::NameClass::Function, name, &alias.span) {
        return None;
    }
    let target = function_signature_path(
        &alias.target,
        &module.uses,
        functions,
        alias.module_name.as_deref(),
        alias.package_name.as_deref(),
        access_targets,
    )?;
    Some(FunctionSignature {
        alias_declaration: None,
        refused_divisor_return: false,
        lowering: crate::types::signatures::FunctionLowering::Declared,
        name: name.clone(),
        target_name: target.target_name.clone(),
        module_name: alias.module_name.clone(),
        package_name: alias.package_name.clone(),
        visibility: Visibility::Public,
        type_parameters: target.type_parameters.clone(),
        params: target.params.clone(),
        variadic: target.variadic.clone(),
        return_type: target.return_type.clone(),
        effects: target.effects.clone(),
        callsite: target.callsite,
        node_id: alias.node_id,
        span: alias.span.clone(),
    })
}
