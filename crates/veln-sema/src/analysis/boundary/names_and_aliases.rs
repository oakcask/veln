use crate::adt::registry::AdtRegistry;
use crate::name_recovery::{
    public_alias_has_invalid_target_leaf, schema_composition_imported_use_for_path_in_owner,
};
use std::collections::{BTreeMap, HashMap};
use veln_ast::{FunctionKind, PublicAliasKind, SurfaceModule, Visibility};
use veln_diagnostics::Diagnostic;
use veln_source::SourceSpan;

use crate::types::{ModuleValueIdentity, TypeEnvironment};

use super::module_boundaries::{
    alias_kind_mismatch_diagnostic, duplicate_name_diagnostic, function_target,
    private_alias_diagnostic, quarantined_function_target, quarantined_schema_target,
    quarantined_type_target, type_target, unresolved_alias_diagnostic,
};

type SeenNames = BTreeMap<(Option<String>, Option<String>, String), (String, SourceSpan)>;

pub(crate) struct CallableNameCollision {
    pub(crate) identity: ModuleValueIdentity,
    pub(crate) diagnostic: Diagnostic,
}

fn record_name(
    seen: &mut SeenNames,
    diagnostics: &mut Vec<Diagnostic>,
    owner: (Option<&str>, Option<&str>),
    name: &str,
    kind: (&'static str, &'static str),
    node_id: String,
    span: &SourceSpan,
) {
    if let Some(diagnostic) = duplicate_name(seen, owner, name, kind, node_id, span) {
        diagnostics.push(diagnostic);
    }
}

fn duplicate_name(
    seen: &mut SeenNames,
    owner: (Option<&str>, Option<&str>),
    name: &str,
    kind: (&'static str, &'static str),
    node_id: String,
    span: &SourceSpan,
) -> Option<Diagnostic> {
    let (namespace, subject) = kind;
    let (package_name, module_name) = owner;
    let key = (
        package_name.map(str::to_owned),
        module_name.map(str::to_owned),
        name.to_string(),
    );
    if let Some((first_node_id, first_span)) = seen.get(&key) {
        Some(duplicate_name_diagnostic(
            name,
            namespace,
            subject,
            node_id,
            span.clone(),
            first_node_id.clone(),
            first_span,
        ))
    } else {
        seen.insert(key, (node_id, span.clone()));
        None
    }
}

pub(crate) fn check_duplicate_function_names(
    module: &SurfaceModule,
) -> (Vec<Diagnostic>, Vec<CallableNameCollision>) {
    let mut collisions = Vec::new();
    let mut seen = SeenNames::new();

    for function in &module.functions {
        let Some(name) = &function.name else {
            continue;
        };
        record_callable_name(
            &mut seen,
            &mut collisions,
            (
                function.package_name.as_deref(),
                function.module_name.as_deref(),
            ),
            name,
            ("function", "function declaration"),
            function.node_id.display(function.kind.node_prefix()),
            &function.span,
        );
    }
    for alias in module
        .aliases
        .iter()
        .filter(|alias| alias.kind == PublicAliasKind::Function)
    {
        let Some(name) = &alias.name else {
            continue;
        };
        record_callable_name(
            &mut seen,
            &mut collisions,
            (alias.package_name.as_deref(), alias.module_name.as_deref()),
            name,
            ("function", "function alias"),
            alias.node_id.display("alias"),
            &alias.span,
        );
    }
    for value in &module.module_values {
        let Some(name) = &value.name else {
            continue;
        };
        record_callable_name(
            &mut seen,
            &mut collisions,
            (value.package_name.as_deref(), value.module_name.as_deref()),
            name,
            ("function", "module value declaration"),
            value.node_id.display("module-value"),
            &value.span,
        );
    }

    let diagnostics = collisions
        .iter()
        .map(|collision| collision.diagnostic.clone())
        .collect();
    (diagnostics, collisions)
}

fn record_callable_name(
    seen: &mut SeenNames,
    collisions: &mut Vec<CallableNameCollision>,
    owner: (Option<&str>, Option<&str>),
    name: &str,
    kind: (&'static str, &'static str),
    node_id: String,
    span: &SourceSpan,
) {
    if let Some(diagnostic) = duplicate_name(seen, owner, name, kind, node_id, span) {
        collisions.push(CallableNameCollision {
            identity: (
                owner.0.map(str::to_owned),
                owner.1.map(str::to_owned),
                name.to_owned(),
            ),
            diagnostic,
        });
    }
}

pub(crate) fn check_duplicate_type_names(module: &SurfaceModule) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut seen = SeenNames::new();

    for type_decl in &module.types {
        let Some(name) = &type_decl.name else {
            continue;
        };
        record_name(
            &mut seen,
            &mut diagnostics,
            (
                type_decl.package_name.as_deref(),
                type_decl.module_name.as_deref(),
            ),
            name,
            ("type", "type declaration"),
            type_decl.node_id.display("type"),
            &type_decl.span,
        );
    }
    for alias in module
        .aliases
        .iter()
        .filter(|alias| alias.kind == PublicAliasKind::Type)
    {
        let Some(name) = &alias.name else {
            continue;
        };
        record_name(
            &mut seen,
            &mut diagnostics,
            (alias.package_name.as_deref(), alias.module_name.as_deref()),
            name,
            ("type", "type alias"),
            alias.node_id.display("alias"),
            &alias.span,
        );
    }

    diagnostics
}

pub(crate) fn check_duplicate_effect_names(module: &SurfaceModule) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut seen = SeenNames::new();

    for effect in &module.effects {
        let Some(name) = &effect.name else {
            continue;
        };
        record_name(
            &mut seen,
            &mut diagnostics,
            (
                effect.package_name.as_deref(),
                effect.module_name.as_deref(),
            ),
            name,
            ("effect", "effect declaration"),
            effect.node_id.display("effect"),
            &effect.span,
        );

        let mut operations = SeenNames::new();
        for operation in &effect.operations {
            let Some(operation_name) = &operation.name else {
                continue;
            };
            record_name(
                &mut operations,
                &mut diagnostics,
                (None, None),
                operation_name,
                ("operation", "effect operation declaration"),
                operation.node_id.display("operation"),
                &operation.name_span,
            );
        }
    }

    diagnostics
}

pub(crate) fn check_duplicate_schema_names(module: &SurfaceModule) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut seen = SeenNames::new();

    for schema in &module.schemas {
        let Some(name) = &schema.name else {
            continue;
        };
        record_name(
            &mut seen,
            &mut diagnostics,
            (
                schema.package_name.as_deref(),
                schema.module_name.as_deref(),
            ),
            name,
            ("schema", "schema declaration"),
            schema.node_id.display("schema"),
            &schema.span,
        );
    }
    for alias in module
        .aliases
        .iter()
        .filter(|alias| alias.kind == PublicAliasKind::Schema)
    {
        let Some(name) = &alias.name else {
            continue;
        };
        record_name(
            &mut seen,
            &mut diagnostics,
            (alias.package_name.as_deref(), alias.module_name.as_deref()),
            name,
            ("schema", "schema alias"),
            alias.node_id.display("alias"),
            &alias.span,
        );
    }

    diagnostics
}

#[derive(Clone, Copy, Debug)]
pub(super) enum SchemaAliasCheckResolution {
    Resolved,
    Private,
    WrongKind(&'static str),
    Cyclic,
    Unresolved,
}

pub(super) fn codec_schema_wrong_kind(
    module: &SurfaceModule,
    package_name: Option<&str>,
    module_name: Option<&str>,
    name: &str,
) -> Option<&'static str> {
    if module.functions.iter().any(|function| {
        function.kind == FunctionKind::Function
            && function.name.as_deref() == Some(name)
            && function.package_name.as_deref() == package_name
            && function.module_name.as_deref() == module_name
    }) {
        return Some("function");
    }
    if module.types.iter().any(|type_decl| {
        type_decl.name.as_deref() == Some(name)
            && type_decl.package_name.as_deref() == package_name
            && type_decl.module_name.as_deref() == module_name
    }) {
        return Some("type");
    }
    if let Some(alias) = module.aliases.iter().find(|alias| {
        alias.name.as_deref() == Some(name)
            && alias.package_name.as_deref() == package_name
            && alias.module_name.as_deref() == module_name
            && !public_alias_has_invalid_target_leaf(module, alias, None)
    }) {
        return match alias.kind {
            PublicAliasKind::Function => Some("function"),
            PublicAliasKind::Type => Some("type"),
            PublicAliasKind::Schema => None,
        };
    }
    None
}

pub(crate) fn check_public_aliases(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let source_functions = module
        .functions
        .iter()
        .map(|function| {
            (
                (
                    function.package_name.as_deref(),
                    function.module_name.as_deref(),
                    function.name.as_deref(),
                ),
                function,
            )
        })
        .collect::<HashMap<_, _>>();
    let alias_targets = environment
        .resolved_function_alias_targets(module)
        .filter_map(|(alias, target)| {
            let target = target.declaration();
            let function = source_functions.get(&(
                target.package_name.as_deref(),
                target.module_name.as_deref(),
                Some(target.name.as_str()),
            ))?;
            if target.span != function.span {
                return None;
            }
            Some((
                (
                    alias.package_name.as_deref(),
                    alias.module_name.as_deref(),
                    alias.name.as_deref(),
                ),
                *function,
            ))
        })
        .collect::<HashMap<_, _>>();
    let mut refinement_exposure_cache = HashMap::new();
    let mut schema_alias_cache = BTreeMap::new();
    for alias in &module.aliases {
        if alias.name.is_none() {
            continue;
        }
        match alias.kind {
            PublicAliasKind::Function => {
                if let Some(function) = alias_targets.get(&(
                    alias.package_name.as_deref(),
                    alias.module_name.as_deref(),
                    alias.name.as_deref(),
                )) {
                    // Report the new boundary that directly publishes a private
                    // declaration. Re-exports inherit that failure and its causes;
                    // reporting every edge would multiply chain diagnostics.
                    let introduces_publication = function.visibility != Visibility::Public
                        && alias.package_name == function.package_name
                        && alias.module_name == function.module_name
                        && alias.target.len() == 1
                        && alias.target.first() == function.name.as_ref();
                    let exposes_private_refinement = introduces_publication
                        && *refinement_exposure_cache
                            .entry((function.package_name.as_deref(), function.module_name.as_deref(), function.name.as_deref()))
                            .or_insert_with(|| crate::analysis::function_signature_has_private_variant_refinement_exposure(function, environment));
                    if exposes_private_refinement {
                        diagnostics.extend(
                            crate::analysis::check_function_alias_refinement_publication(
                                function,
                                alias,
                                environment,
                            ),
                        );
                    }
                } else {
                    diagnostics.extend(check_function_alias_target(
                        module,
                        alias,
                        alias.module_name.as_deref(),
                        environment,
                    ));
                }
            }
            PublicAliasKind::Type => diagnostics.extend(check_type_alias_target(
                module,
                alias,
                alias.module_name.as_deref(),
                &environment.adts,
            )),
            PublicAliasKind::Schema => {
                match resolve_schema_alias_check_reference(
                    module,
                    &alias.target,
                    alias.module_name.as_deref(),
                    alias.package_name.as_deref(),
                    false,
                    &mut Vec::new(),
                    &mut schema_alias_cache,
                ) {
                    SchemaAliasCheckResolution::Resolved => {}
                    SchemaAliasCheckResolution::Private => {
                        diagnostics.push(private_alias_diagnostic(alias));
                    }
                    SchemaAliasCheckResolution::WrongKind(actual_kind) => {
                        diagnostics.push(alias_kind_mismatch_diagnostic(
                            alias,
                            "schema",
                            actual_kind,
                        ));
                    }
                    SchemaAliasCheckResolution::Cyclic => {
                        diagnostics.push(unresolved_alias_diagnostic(alias, "schema"));
                    }
                    SchemaAliasCheckResolution::Unresolved => {
                        if quarantined_schema_target(
                            module,
                            &alias.target,
                            alias.module_name.as_deref(),
                            alias.package_name.as_deref(),
                        )
                        .is_none()
                        {
                            diagnostics.push(unresolved_alias_diagnostic(alias, "schema"));
                        }
                    }
                }
            }
        }
    }
    diagnostics
}

pub(super) fn check_function_alias_target(
    module: &SurfaceModule,
    alias: &veln_ast::PublicAlias,
    module_name: Option<&str>,
    environment: &TypeEnvironment,
) -> Option<Diagnostic> {
    if environment.resolves_available_module_value_alias_target(
        &alias.target,
        module_name,
        alias.package_name.as_deref(),
    ) {
        Some(alias_kind_mismatch_diagnostic(
            alias,
            "function",
            "module_value",
        ))
    } else if alias.name.as_ref().is_some_and(|name| {
        environment
            .unqualified_function_in_owner(name, module_name, alias.package_name.as_deref())
            .found()
            .is_some_and(|function| function.span == alias.span)
    }) || function_target(
        module,
        &alias.target,
        module_name,
        alias.package_name.as_deref(),
    )
    .is_some_and(|function| {
        !environment.function_is_published(function)
            || alias
                .name
                .as_deref()
                .is_some_and(|name| !super::module_boundaries::valid_function_name(name))
    }) || quarantined_function_target(
        module,
        &alias.target,
        module_name,
        alias.package_name.as_deref(),
    )
    .is_some()
    {
        None
    } else if type_target(
        module,
        &alias.target,
        module_name,
        alias.package_name.as_deref(),
    )
    .is_some()
    {
        Some(alias_kind_mismatch_diagnostic(alias, "function", "type"))
    } else {
        Some(unresolved_alias_diagnostic(alias, "function"))
    }
}

pub(super) fn check_type_alias_target(
    module: &SurfaceModule,
    alias: &veln_ast::PublicAlias,
    module_name: Option<&str>,
    adts: &AdtRegistry,
) -> Option<Diagnostic> {
    if adts.resolves_type_alias(alias)
        || type_target(
            module,
            &alias.target,
            module_name,
            alias.package_name.as_deref(),
        )
        .is_some()
        || quarantined_type_target(
            module,
            &alias.target,
            module_name,
            alias.package_name.as_deref(),
        )
        .is_some()
        || is_standard_type_alias_target(
            module,
            &alias.target,
            module_name,
            alias.package_name.as_deref(),
        )
    {
        None
    } else if function_target(
        module,
        &alias.target,
        module_name,
        alias.package_name.as_deref(),
    )
    .is_some()
    {
        Some(alias_kind_mismatch_diagnostic(alias, "type", "function"))
    } else {
        Some(unresolved_alias_diagnostic(alias, "type"))
    }
}

fn is_standard_type_alias_target(
    module: &SurfaceModule,
    segments: &[String],
    current_module: Option<&str>,
    current_package: Option<&str>,
) -> bool {
    match segments {
        [name] => {
            matches!(name.as_str(), "WallTime" | "SourceLocation")
                || crate::adt::is_opaque_builtin_type(name)
        }
        [_, .., name] if matches!(name.as_str(), "WallTime" | "SourceLocation" | "ByteCount") => {
            crate::name_recovery::normal_imported_use_for_path_in_owner(
                module,
                &segments[..segments.len() - 1],
                current_module,
                current_package,
            )
            .is_some_and(|use_decl| {
                let target = use_decl.resolved_target();
                target.package.as_deref() == Some("std") && target.module == "std::prelude"
            })
        }
        _ => false,
    }
}

pub(super) fn resolve_schema_alias_check_reference(
    module: &SurfaceModule,
    segments: &[String],
    current_module: Option<&str>,
    current_package: Option<&str>,
    allow_private_local_schema: bool,
    visited_aliases: &mut Vec<(Option<String>, Option<String>, String)>,
    cache: &mut BTreeMap<(Option<String>, Option<String>, String), SchemaAliasCheckResolution>,
) -> SchemaAliasCheckResolution {
    match segments {
        [name] => resolve_schema_alias_check_in_module(
            module,
            current_package,
            current_module,
            name,
            allow_private_local_schema,
            visited_aliases,
            cache,
        ),
        [_, .., name] => {
            let Some(use_decl) = schema_composition_imported_use_for_path_in_owner(
                module,
                &segments[..segments.len() - 1],
                current_module,
                current_package,
            ) else {
                return SchemaAliasCheckResolution::Unresolved;
            };
            let target = use_decl.resolved_target();
            resolve_schema_alias_check_in_module(
                module,
                target.package.as_deref(),
                Some(&target.module),
                name,
                false,
                visited_aliases,
                cache,
            )
        }
        _ => SchemaAliasCheckResolution::Unresolved,
    }
}

pub(super) fn resolve_schema_alias_check_in_module(
    module: &SurfaceModule,
    package_name: Option<&str>,
    module_name: Option<&str>,
    name: &str,
    allow_private_schema: bool,
    visited_aliases: &mut Vec<(Option<String>, Option<String>, String)>,
    cache: &mut BTreeMap<(Option<String>, Option<String>, String), SchemaAliasCheckResolution>,
) -> SchemaAliasCheckResolution {
    if let Some(schema) = module.schemas.iter().find(|schema| {
        schema.name.as_deref() == Some(name)
            && schema.package_name.as_deref() == package_name
            && schema.module_name.as_deref() == module_name
    }) {
        return if allow_private_schema || schema.visibility == Visibility::Public {
            SchemaAliasCheckResolution::Resolved
        } else {
            SchemaAliasCheckResolution::Private
        };
    }

    if let Some(alias) = module.aliases.iter().find(|alias| {
        alias.kind == PublicAliasKind::Schema
            && alias.name.as_deref() == Some(name)
            && alias.package_name.as_deref() == package_name
            && alias.module_name.as_deref() == module_name
    }) {
        return resolve_schema_alias_check_target(module, alias, visited_aliases, cache);
    }

    codec_schema_wrong_kind(module, package_name, module_name, name).map_or(
        SchemaAliasCheckResolution::Unresolved,
        SchemaAliasCheckResolution::WrongKind,
    )
}

pub(super) fn resolve_schema_alias_check_target(
    module: &SurfaceModule,
    alias: &veln_ast::PublicAlias,
    visited_aliases: &mut Vec<(Option<String>, Option<String>, String)>,
    cache: &mut BTreeMap<(Option<String>, Option<String>, String), SchemaAliasCheckResolution>,
) -> SchemaAliasCheckResolution {
    let Some(name) = &alias.name else {
        return SchemaAliasCheckResolution::Unresolved;
    };
    let key = (
        alias.package_name.clone(),
        alias.module_name.clone(),
        name.clone(),
    );
    if let Some(resolution) = cache.get(&key) {
        return *resolution;
    }
    if visited_aliases.contains(&key) {
        return SchemaAliasCheckResolution::Cyclic;
    }

    visited_aliases.push(key.clone());
    let resolution = resolve_schema_alias_check_reference(
        module,
        &alias.target,
        alias.module_name.as_deref(),
        alias.package_name.as_deref(),
        false,
        visited_aliases,
        cache,
    );
    visited_aliases.pop();
    cache.insert(key, resolution);
    resolution
}
