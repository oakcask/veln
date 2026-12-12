use super::*;

fn unpublishable_function_declarations(
    module: &SurfaceModule,
    functions: &[FunctionSignature],
    environment: &TypeEnvironment,
) -> HashSet<FunctionPublicationKey> {
    // Publication eligibility belongs to the signature, not to the source
    // visibility. Private bodies keep their local types; only an attempted
    // public alias is withheld when that signature cannot cross the boundary.
    let alias_target_keys = crate::types::public_aliases::function_alias_targets(module, functions)
        .map(|(_, target)| function_publication_key(target.declaration()))
        .collect::<HashSet<_>>();
    module
        .functions
        .iter()
        .filter(|function| {
            function.visibility == Visibility::Public
                || alias_target_keys.contains(&source_function_publication_key(function))
        })
        .filter(|function| {
            crate::analysis::function_signature_has_private_variant_refinement_exposure(
                function,
                environment,
            ) || crate::analysis::function_signature_depends_on_quarantined_adt(
                function,
                environment,
            )
        })
        .map(source_function_publication_key)
        .collect()
}

impl TypeEnvironment {
    // This gate is shared by provisional queries and final publication. It
    // checks source annotations, not quarantined/recovered signature shapes,
    // and follows terminal declaration identity through imported aliases.
    pub(crate) fn function_alias_publication_filter(
        &self,
        module: &SurfaceModule,
        functions: &[FunctionSignature],
    ) -> impl Fn(&FunctionSignature) -> bool + use<> {
        let mut unpublishable = if module
            .aliases
            .iter()
            .any(|alias| alias.kind == PublicAliasKind::Function)
        {
            unpublishable_function_declarations(module, functions, self)
        } else {
            HashSet::new()
        };
        unpublishable.extend(self.unpublished_functions.iter().cloned());
        move |target| !unpublishable.contains(&function_publication_key(target.declaration()))
    }
}

pub(super) fn finish_function_facts(module: &SurfaceModule, environment: &mut TypeEnvironment) {
    let unpublishable =
        unpublishable_function_declarations(module, &environment.functions, environment);
    environment.unpublished_functions.extend(
        module
            .functions
            .iter()
            .filter(|function| function.visibility == Visibility::Public)
            .map(source_function_publication_key)
            .filter(|key| unpublishable.contains(key)),
    );
    let aliases =
        function_alias_declarations_with_target_filter(module, &environment.functions, |target| {
            let key = function_publication_key(target.declaration());
            !unpublishable.contains(&key) && !environment.unpublished_functions.contains(&key)
        });
    environment.functions.extend(aliases);
    environment.functions_by_name = function_name_index(&environment.functions);
    environment.function_type_parameters_by_identity =
        function_type_parameter_provenance_index(&environment.functions);
}
