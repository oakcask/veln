use super::*;
use crate::semantic_model::FunctionKey;
use crate::types::call_query_facts::{
    CyclicEffectArgument, EffectArgumentObservations, ExplicitCallSite, ExplicitCallTypes,
};
use crate::types::effect_inference::callable_replay_dependencies;

// A release trial owns only its write closure and immediate immutable inputs.
// Global bodies, signature tables and witness maps are never cloned per trial.
// Unsupported owner/contributor relationships retain the whole-module path.
pub(super) struct Plan {
    regions: Vec<Region>,
    by_site: HashMap<ExplicitCallSite, usize>,
}

pub(super) struct Region {
    pub(super) module: SurfaceModule,
    pub(super) seeds: Vec<PrivateTypeSeed>,
    pub(super) failures: EffectArgumentObservations,
    signature_indices: Vec<usize>,
    calls: ExplicitCallTypes,
    witness_sites: Vec<ExplicitCallSite>,
}

fn key(function: &FunctionSignature) -> FunctionKey {
    (
        function.package_name.clone(),
        function.module_name.clone(),
        function.name.clone(),
    )
}

fn owner(
    site: &ExplicitCallSite,
    starts: &BTreeMap<ExplicitCallSite, usize>,
    module: &SurfaceModule,
) -> Option<usize> {
    let (_, &index) = starts.range(..=site.clone()).next_back()?;
    site.is_in_function(&module.functions[index])
        .then_some(index)
}

impl Plan {
    pub(super) fn new(
        inference: &coupled::Inference<'_>,
        functions: &mut [FunctionSignature],
        handlers: &mut [HandlerSignature],
        calls: &Arc<ExplicitCallTypes>,
        candidates: &[(ExplicitCallSite, CyclicEffectArgument)],
        failures: &EffectArgumentObservations,
    ) -> Option<Self> {
        let module = inference.module;
        // Alias publication and handler-clause contributors need their own
        // scoped ownership model. Do not guess at an incomplete closure.
        if !module.handlers.is_empty()
            || !module.module_values.is_empty()
            || !module.invalid_names.is_empty()
            || module
                .aliases
                .iter()
                .any(|alias| alias.kind == PublicAliasKind::Function)
            || module
                .functions
                .iter()
                .any(|function| function.kind != FunctionKind::Function)
        {
            return None;
        }
        #[cfg(test)]
        crate::types::effect_inference_counters::record_coupled_replay_plan_functions(
            module.functions.len(),
        );
        let mut ast_by_key = BTreeMap::new();
        let mut starts = BTreeMap::new();
        for (index, function) in module.functions.iter().enumerate() {
            let name = function.name.clone()?;
            let key = (
                function.package_name.clone(),
                function.module_name.clone(),
                name,
            );
            if ast_by_key.insert(key, index).is_some()
                || starts
                    .insert(ExplicitCallSite::function_start(function), index)
                    .is_some()
            {
                return None;
            }
        }
        let mut signature_by_key = BTreeMap::new();
        let mut aliases_by_declaration = BTreeMap::<_, Vec<_>>::new();
        for (index, signature) in functions.iter().enumerate() {
            if let Some(declaration) = &signature.alias_declaration {
                aliases_by_declaration
                    .entry(key(declaration))
                    .or_default()
                    .push(index);
            }
            if signature_by_key.insert(key(signature), index).is_some() {
                return None;
            }
        }
        let graph = callable_replay_dependencies(
            module,
            functions,
            &inference.declarations.effects,
            handlers,
            inference.inference_adts.clone(),
            inference.validation_environment,
            calls,
        )?;
        let mut forward = vec![BTreeSet::new(); module.functions.len()];
        let mut reads = vec![BTreeSet::new(); module.functions.len()];
        let mut seeded = BTreeMap::new();
        for seed in &inference.seeds {
            let owner = *ast_by_key.get(&key(&functions[seed.index]))?;
            seeded.insert(owner, seed);
        }
        for (dependency, users) in &graph {
            let signature = *signature_by_key.get(dependency)?;
            let dependency_owner = ast_by_key.get(dependency).copied();
            for user in users {
                let user = *ast_by_key.get(user)?;
                reads[user].insert(signature);
                // Immutable aliases from the reusable base keep their exposed
                // lookup names alongside the terminal signature. Source alias
                // publication still uses the conservative full replay path.
                reads[user].extend(
                    aliases_by_declaration
                        .get(dependency)
                        .into_iter()
                        .flatten()
                        .copied(),
                );
                if let Some(dependency) = dependency_owner {
                    forward[dependency].insert(user);
                    // Resetting a private slot invalidates every contributor,
                    // including a caller with an otherwise unchanged result.
                    // Conversely a changed caller can constrain that slot.
                    if seeded.contains_key(&dependency) {
                        forward[user].insert(dependency);
                    }
                }
            }
        }
        if ast_by_key.keys().any(|key| !graph.contains_key(key)) {
            return None;
        }
        let mut owner_calls = vec![ExplicitCallTypes::default(); module.functions.len()];
        for (site, fact) in &calls.calls {
            owner_calls[owner(site, &starts, module)?]
                .calls
                .insert(site.clone(), fact.clone());
        }
        for (site, arguments) in &calls.arguments {
            owner_calls[owner(site, &starts, module)?]
                .arguments
                .insert(site.clone(), arguments.clone());
        }
        for (site, arguments) in &calls.recoverable_arguments {
            owner_calls[owner(site, &starts, module)?]
                .recoverable_arguments
                .insert(site.clone(), arguments.clone());
        }
        let mut owner_witnesses = vec![Vec::new(); module.functions.len()];
        for site in calls.cyclic_effect_arguments.keys() {
            owner_witnesses[owner(site, &starts, module)?].push(site.clone());
        }
        let mut owner_failures =
            vec![EffectArgumentObservations::default(); module.functions.len()];
        for (site, arguments) in &failures.arguments {
            owner_failures[owner(site, &starts, module)?]
                .arguments
                .insert(site.clone(), arguments.clone());
        }
        let mut plan = Self {
            regions: Vec::new(),
            by_site: HashMap::new(),
        };
        let mut region_by_writes = BTreeMap::new();
        let mut region_by_root = HashMap::new();
        for (site, _) in candidates {
            let root = owner(site, &starts, module)?;
            let region_index = if let Some(&region) = region_by_root.get(&root) {
                region
            } else {
                let mut writes = BTreeSet::from([root]);
                let mut dirty = vec![root];
                while let Some(next) = dirty.pop() {
                    for &user in &forward[next] {
                        if writes.insert(user) {
                            dirty.push(user);
                        }
                    }
                }
                let writes = writes.into_iter().collect::<Vec<_>>();
                let region_index = if let Some(&region) = region_by_writes.get(&writes) {
                    region
                } else {
                    let mut signatures = BTreeSet::new();
                    let mut scoped_calls = ExplicitCallTypes {
                        local_annotations: calls.local_annotations.clone(),
                        annotation_effects: calls.annotation_effects.clone(),
                        ..Default::default()
                    };
                    let mut witness_sites = Vec::new();
                    let mut scoped_failures = EffectArgumentObservations::default();
                    for &write in &writes {
                        let function = &module.functions[write];
                        let key = (
                            function.package_name.clone(),
                            function.module_name.clone(),
                            function.name.clone()?,
                        );
                        signatures.insert(*signature_by_key.get(&key)?);
                        signatures.extend(reads[write].iter().copied());
                        scoped_calls.calls.extend(owner_calls[write].calls.clone());
                        scoped_calls
                            .arguments
                            .extend(owner_calls[write].arguments.clone());
                        scoped_calls
                            .recoverable_arguments
                            .extend(owner_calls[write].recoverable_arguments.clone());
                        witness_sites.extend(owner_witnesses[write].iter().cloned());
                        scoped_failures.extend(owner_failures[write].clone());
                    }
                    let signature_indices = signatures.into_iter().collect::<Vec<_>>();
                    let mut seeds = Vec::new();
                    for (local, &global) in signature_indices.iter().enumerate() {
                        let key = key(&functions[global]);
                        if calls.inferred_declarations.contains(&key) {
                            scoped_calls.inferred_declarations.insert(key.clone());
                        }
                        if let Some(caller) = calls.recursive_callers.get(&key) {
                            scoped_calls
                                .recursive_callers
                                .insert(key.clone(), caller.clone());
                        }
                        if let Some(scheme) = calls.joint_schemes.get(&key) {
                            scoped_calls
                                .joint_schemes
                                .insert(key.clone(), scheme.clone());
                        }
                        if let Some(&ast) = ast_by_key.get(&key)
                            && writes.binary_search(&ast).is_ok()
                            && let Some(seed) = seeded.get(&ast)
                        {
                            let mut seed = (*seed).clone();
                            seed.index = local;
                            seeds.push(seed);
                        }
                    }
                    let scoped_module = SurfaceModule {
                        module: module.module.clone(),
                        uses: module.uses.clone(),
                        aliases: module.aliases.clone(),
                        effects: module.effects.clone(),
                        handlers: Vec::new(),
                        types: module.types.clone(),
                        schemas: module.schemas.clone(),
                        module_values: Vec::new(),
                        functions: writes
                            .iter()
                            .map(|&index| module.functions[index].clone())
                            .collect(),
                        invalid_names: Vec::new(),
                    };
                    let region = plan.regions.len();
                    plan.regions.push(Region {
                        module: scoped_module,
                        seeds,
                        failures: scoped_failures,
                        signature_indices,
                        calls: scoped_calls,
                        witness_sites,
                    });
                    region_by_writes.insert(writes, region);
                    region
                };
                region_by_root.insert(root, region_index);
                region_index
            };
            plan.by_site.insert(site.clone(), region_index);
        }
        Some(plan)
    }

    pub(super) fn region(&self, site: &ExplicitCallSite) -> Option<&Region> {
        self.by_site.get(site).map(|&index| &self.regions[index])
    }
}

impl Region {
    pub(super) fn snapshot(
        &self,
        functions: &[FunctionSignature],
        calls: &ExplicitCallTypes,
    ) -> (Vec<FunctionSignature>, Arc<ExplicitCallTypes>) {
        #[cfg(test)]
        {
            crate::types::effect_inference_counters::record_coupled_replay_signature_copies(
                self.signature_indices.len(),
            );
            crate::types::effect_inference_counters::record_coupled_replay_witness_entries(
                self.witness_sites.len(),
            );
        }
        let signatures = self
            .signature_indices
            .iter()
            .map(|&index| functions[index].clone())
            .collect();
        let mut local_calls = self.calls.clone();
        local_calls.cyclic_effect_arguments = Arc::new(
            self.witness_sites
                .iter()
                .filter_map(|site| {
                    calls
                        .cyclic_effect_arguments
                        .get(site)
                        .map(|arguments| (site.clone(), arguments.clone()))
                })
                .collect(),
        );
        (signatures, Arc::new(local_calls))
    }
}
