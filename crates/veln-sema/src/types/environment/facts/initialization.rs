use super::*;

pub(super) fn initial_environment(
    module: &SurfaceModule,
    base: Option<&TypeEnvironment>,
    declarations: DeclarationFacts,
    callables: CallableFacts,
    symbols: SymbolFacts,
) -> TypeEnvironment {
    let (module_values, module_values_by_identity) = inherited_module_values(base);
    let uses = symbols.uses;
    let adts = declarations.adts;
    let type_symbol_index = named_type_symbol_index(&symbols.type_symbols);
    TypeEnvironment {
        explicit_calls: callables.explicit_calls,
        numeric_shape_types: Arc::default(),
        local_annotation_acceptance: callables.local_annotation_acceptance,
        resolution_use_index: Arc::default(),
        recursive_groups: HashMap::new(),
        explicit_generic_declarations: base
            .map(|base| base.explicit_generic_declarations.clone())
            .unwrap_or_default(),
        module_values,
        module_values_by_identity,
        bare_module_value_exports: HashMap::new(),
        bare_function_exports: HashMap::new(),
        bare_module_value_import_targets: HashMap::new(),
        module_value_import_owners: HashMap::new(),
        representative_bare_module_value_imports: HashMap::new(),
        bare_module_value_cache: Arc::new(std::sync::RwLock::new(HashMap::new())),
        qualified_module_value_imports: HashMap::new(),
        exact_module_value_imports: exact_module_value_import_paths(&uses),
        blocked_exact_module_value_imports: symbols.blocked_exact_import_paths,
        public_module_value_identities: HashSet::new(),
        functions: callables.functions.into(),
        functions_by_name: HashMap::new(),
        function_type_parameters_by_identity: HashMap::new(),
        unpublished_functions: base
            .map(|base| base.unpublished_functions.clone())
            .unwrap_or_default(),
        function_recovery_signatures: Vec::new(),
        function_recoveries: BTreeMap::new(),
        constructor_recoveries: BTreeMap::new(),
        import_constructor_recoveries: BTreeMap::new(),
        effects: declarations.effects,
        handlers: callables.handlers,
        schema_symbols: symbols.schema_symbols,
        type_symbols: symbols.type_symbols,
        type_symbol_index,
        uses,
        quarantined_uses: symbols.quarantined_uses,
        invalid_names: module.invalid_names.clone(),
        adts,
        companion_function_access_targets: symbols.companion_function_access_targets,
        companion_module_value_access_targets: symbols.companion_module_value_access_targets,
        companion_schema_access_targets: symbols.companion_schema_access_targets,
        companion_effect_access_targets: declarations.companion_effect_access_targets,
    }
}

fn inherited_module_values(
    base: Option<&TypeEnvironment>,
) -> (
    Vec<ModuleValueSignature>,
    HashMap<ModuleValueIdentity, ModuleValueIndex>,
) {
    base.map(|base| {
        (
            base.module_values.clone(),
            base.module_values_by_identity.clone(),
        )
    })
    .unwrap_or_default()
}
