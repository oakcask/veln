use super::*;
use veln_ast::{Function, PublicAlias};

type DeclarationOwner<'a> = (Option<&'a str>, Option<&'a str>, Option<&'a str>);

pub(super) struct FunctionAliasPublication<'a> {
    alias_targets: HashMap<DeclarationOwner<'a>, &'a Function>,
    refinement_exposure_cache: HashMap<DeclarationOwner<'a>, bool>,
}

impl<'a> FunctionAliasPublication<'a> {
    pub(super) fn new(module: &'a SurfaceModule, environment: &'a TypeEnvironment) -> Self {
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
        FunctionAliasPublication {
            alias_targets,
            refinement_exposure_cache: HashMap::new(),
        }
    }

    pub(super) fn check_source_target(
        &mut self,
        alias: &PublicAlias,
        environment: &TypeEnvironment,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        if let Some(function) = self.alias_targets.get(&(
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
                && *self
                    .refinement_exposure_cache
                    .entry((
                        function.package_name.as_deref(),
                        function.module_name.as_deref(),
                        function.name.as_deref(),
                    ))
                    .or_insert_with(|| {
                        crate::analysis::function_signature_has_private_variant_refinement_exposure(
                            function,
                            environment,
                        )
                    });
            if exposes_private_refinement {
                diagnostics.extend(
                    crate::analysis::check_function_alias_refinement_publication(
                        function,
                        alias,
                        environment,
                    ),
                );
            }

            true
        } else {
            false
        }
    }
}
