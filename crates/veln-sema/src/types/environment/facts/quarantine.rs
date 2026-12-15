use super::*;
use std::collections::{HashMap, HashSet, VecDeque};

type SourceTypeKey = (Option<String>, Option<String>, String);
type DependentTypes = HashMap<String, Vec<(SourceTypeKey, String)>>;

pub(super) fn quarantine_invalid_variant_refinement_signatures(
    module: &SurfaceModule,
    environment: &mut TypeEnvironment,
) {
    let validation_environment = environment.clone();
    let mut declarations = std::mem::take(&mut environment.functions).into_declarations();
    quarantine_invalid_variant_refinement_function_types(
        module,
        &validation_environment,
        &mut declarations,
    );
    environment.functions = declarations.into();
    quarantine_invalid_variant_refinement_effect_types(
        module,
        &validation_environment,
        &mut environment.effects,
    );
    quarantine_invalid_variant_refinement_handler_types(
        module,
        &validation_environment,
        &mut environment.handlers,
    );
    quarantine_invalid_variant_refinement_adt_payload_types(
        module,
        &validation_environment,
        &mut environment.adts,
    );
}

pub(super) fn quarantine_invalid_variant_refinement_declaration_types(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    effects: &mut [EffectSignature],
    adts: &mut Arc<AdtRegistry>,
) {
    quarantine_invalid_variant_refinement_effect_types(module, environment, effects);
    quarantine_invalid_variant_refinement_adt_payload_types(module, environment, adts);
    let mut invalid_types = initially_invalid_declaration_types(module, environment);
    if invalid_types.is_empty()
        && environment
            .adts
            .quarantined_type_identities()
            .next()
            .is_none()
    {
        return;
    }
    let (dependent_types, mut invalid_identities) =
        declaration_type_dependencies(module, environment, &invalid_types);
    propagate_invalid_declaration_types(
        &mut invalid_types,
        &dependent_types,
        &mut invalid_identities,
    );
    if !invalid_types.is_empty() {
        Arc::make_mut(adts).quarantine_public_source_types(&invalid_types);
    }
}

fn initially_invalid_declaration_types(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
) -> HashSet<SourceTypeKey> {
    module
        .types
        .iter()
        .filter(|declaration| {
            crate::analysis::adt_has_private_variant_refinement_exposure(declaration, environment)
        })
        .filter_map(|declaration| {
            Some((
                declaration.package_name.clone(),
                declaration.module_name.clone(),
                declaration.name.clone()?,
            ))
        })
        .collect()
}

fn declaration_type_dependencies(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    invalid_types: &HashSet<SourceTypeKey>,
) -> (DependentTypes, VecDeque<String>) {
    let mut dependent_types = DependentTypes::new();
    let mut invalid_identities = environment
        .adts
        .quarantined_type_identities()
        .cloned()
        .collect::<VecDeque<_>>();
    for declaration in &module.types {
        let Some(name) = declaration.name.as_ref() else {
            continue;
        };
        let Some(descriptor) = environment.adts.descriptor_for_type_path(
            name,
            declaration.params.len(),
            declaration.module_name.as_deref(),
            &environment.uses,
        ) else {
            continue;
        };
        let key = (
            declaration.package_name.clone(),
            declaration.module_name.clone(),
            name.clone(),
        );
        let identity = descriptor.identity();
        if invalid_types.contains(&key) {
            invalid_identities.push_back(identity.clone());
        }
        for dependency in
            crate::analysis::adt_publication_dependency_identities(declaration, environment)
        {
            dependent_types
                .entry(dependency)
                .or_default()
                .push((key.clone(), identity.clone()));
        }
    }
    (dependent_types, invalid_identities)
}

fn propagate_invalid_declaration_types(
    invalid_types: &mut HashSet<SourceTypeKey>,
    dependent_types: &DependentTypes,
    invalid_identities: &mut VecDeque<String>,
) {
    while let Some(identity) = invalid_identities.pop_front() {
        let Some(dependents) = dependent_types.get(&identity) else {
            continue;
        };
        for (key, dependent_identity) in dependents {
            if invalid_types.insert(key.clone()) {
                invalid_identities.push_back(dependent_identity.clone());
            }
        }
    }
}

fn annotation_has_invalid_refinement(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[veln_ast::TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameters: &[String],
) -> bool {
    crate::analysis::annotation_has_invalid_refinement(
        refinements,
        paths,
        current_module,
        environment,
        type_parameters,
    )
}

fn params_have_invalid_refinement(
    params: &[veln_ast::Param],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> bool {
    params.iter().any(|param| {
        annotation_has_invalid_refinement(
            &param.ty_refinements,
            &param.ty_paths,
            current_module,
            environment,
            &[],
        )
    })
}

#[derive(PartialEq, Eq)]
struct SourceDeclarationKey<'a> {
    package: Option<&'a str>,
    module: Option<&'a str>,
    span: &'a veln_source::SourceSpan,
}

impl std::hash::Hash for SourceDeclarationKey<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let position = |p: veln_source::LineCol| (p.line, p.column, p.offset);
        self.package.hash(state);
        self.module.hash(state);
        self.span.file.hash(state);
        position(self.span.start).hash(state);
        position(self.span.end).hash(state);
        self.span.original_path().hash(state);
        self.span.original_start().map(position).hash(state);
        self.span.original_end().map(position).hash(state);
    }
}

fn source_declaration_key<'a>(
    package: Option<&'a str>,
    module: Option<&'a str>,
    span: &'a veln_source::SourceSpan,
) -> SourceDeclarationKey<'a> {
    SourceDeclarationKey {
        package,
        module,
        span,
    }
}

pub(super) fn quarantine_invalid_variant_refinement_function_types(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    functions: &mut [FunctionSignature],
) {
    let declarations = module
        .functions
        .iter()
        .filter(|function| {
            function.kind == FunctionKind::Function
                && function
                    .name
                    .as_ref()
                    .is_some_and(|name| name.as_bytes().first().is_some_and(u8::is_ascii_lowercase))
        })
        .map(|function| {
            crate::pipeline::record_variant_refinement_base_work(1);
            (
                (
                    source_declaration_key(
                        function.package_name.as_deref(),
                        function.module_name.as_deref(),
                        &function.span,
                    ),
                    function.node_id,
                ),
                function,
            )
        })
        .collect::<HashMap<_, _>>();
    for signature in functions {
        crate::pipeline::record_variant_refinement_base_work(1);
        let key = (
            source_declaration_key(
                signature.package_name.as_deref(),
                signature.module_name.as_deref(),
                &signature.span,
            ),
            signature.node_id,
        );
        let Some(function) = declarations.get(&key) else {
            continue;
        };
        if !function_has_invalid_variant_refinement(module, function, environment) {
            continue;
        }
        signature.params.fill(Type::Unknown);
        if let Some(variadic) = &mut signature.variadic {
            *variadic = Type::Unknown;
        }
        signature.return_type = Type::Unknown;
    }
}

fn function_has_invalid_refinement(function: &Function, environment: &TypeEnvironment) -> bool {
    params_have_invalid_refinement(
        &function.params,
        function.module_name.as_deref(),
        environment,
    ) || annotation_has_invalid_refinement(
        &function.return_type_refinements,
        &function.return_type_paths,
        function.module_name.as_deref(),
        environment,
        &[],
    )
}

pub(super) fn function_has_invalid_variant_refinement(
    _module: &SurfaceModule,
    function: &Function,
    environment: &TypeEnvironment,
) -> bool {
    function_has_invalid_refinement(function, environment)
        || crate::analysis::function_has_private_variant_refinement_exposure(function, environment)
        || crate::analysis::function_depends_on_quarantined_adt(function, environment)
}

fn quarantine_invalid_variant_refinement_effect_types(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    effects: &mut [EffectSignature],
) {
    let declarations = module
        .effects
        .iter()
        .filter(|effect| effect.name.is_some())
        .map(|effect| {
            (
                source_declaration_key(
                    effect.package_name.as_deref(),
                    effect.module_name.as_deref(),
                    &effect.span,
                ),
                effect,
            )
        })
        .collect::<HashMap<_, _>>();
    for signature in effects {
        let key = source_declaration_key(
            signature.package_name.as_deref(),
            signature.module_name.as_deref(),
            &signature.span,
        );
        let Some(effect) = declarations.get(&key) else {
            continue;
        };
        let operations = effect
            .operations
            .iter()
            .filter(|operation| operation.name.is_some())
            .map(|operation| {
                (
                    (
                        operation.node_id,
                        (
                            operation.name_span.start.offset,
                            operation.name_span.end.offset,
                        ),
                    ),
                    operation,
                )
            })
            .collect::<HashMap<_, _>>();
        for signature in &mut signature.operations {
            let key = (
                signature.node_id,
                (
                    signature.name_span.start.offset,
                    signature.name_span.end.offset,
                ),
            );
            let Some(operation) = operations.get(&key) else {
                continue;
            };
            crate::pipeline::record_variant_refinement_base_work(1);
            let invalid = params_have_invalid_refinement(
                &operation.params,
                effect.module_name.as_deref(),
                environment,
            ) || annotation_has_invalid_refinement(
                &operation.return_type_refinements,
                &operation.return_type_paths,
                effect.module_name.as_deref(),
                environment,
                &[],
            );
            if !invalid {
                continue;
            }
            #[cfg(feature = "typing-oracle")]
            {
                signature.quarantined_signature = true;
            }
            signature.params.fill(Type::Unknown);
            signature.return_type = Type::Unknown;
        }
    }
}

pub(super) fn quarantine_invalid_variant_refinement_handler_types(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    handlers: &mut [HandlerSignature],
) {
    let declarations = module
        .handlers
        .iter()
        .filter(|handler| handler.name.is_some())
        .map(|handler| {
            (
                source_declaration_key(
                    handler.package_name.as_deref(),
                    handler.module_name.as_deref(),
                    &handler.span,
                ),
                handler,
            )
        })
        .collect::<HashMap<_, _>>();
    for signature in handlers {
        crate::pipeline::record_variant_refinement_base_work(1);
        let key = source_declaration_key(
            signature.package_name.as_deref(),
            signature.module_name.as_deref(),
            &signature.declaration_span,
        );
        let Some(handler) = declarations.get(&key) else {
            continue;
        };
        if !params_have_invalid_refinement(
            &handler.params,
            handler.module_name.as_deref(),
            environment,
        ) {
            continue;
        }
        #[cfg(feature = "typing-oracle")]
        {
            signature.quarantined_signature = true;
        }
        signature.params.fill(Type::Unknown);
    }
}

fn quarantine_invalid_variant_refinement_adt_payload_types(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    adts: &mut Arc<AdtRegistry>,
) {
    let mut invalid = HashSet::new();
    for declaration in &module.types {
        let Some(type_name) = declaration.name.as_deref() else {
            continue;
        };
        for variant in &declaration.variants {
            crate::pipeline::record_variant_refinement_base_work(1);
            if !variant.fields.iter().any(|field| {
                annotation_has_invalid_refinement(
                    &field.ty_refinements,
                    &field.ty_paths,
                    declaration.module_name.as_deref(),
                    environment,
                    &declaration.params,
                )
            }) {
                continue;
            }
            let Some(variant_name) = variant.name.as_deref() else {
                continue;
            };
            invalid.insert((
                declaration.package_name.clone(),
                declaration.module_name.clone(),
                type_name.to_string(),
                variant_name.to_string(),
            ));
        }
    }
    if invalid.is_empty() {
        return;
    }
    let work = Arc::make_mut(adts).quarantine_source_variant_payload_types(&invalid);
    crate::pipeline::record_variant_refinement_base_work(work);
}

#[cfg(test)]
mod tests;
