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
    read_aliases: Vec<(usize, veln_ast::PublicAlias)>,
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

fn publication_key(alias: &veln_ast::PublicAlias) -> FunctionKey {
    (
        alias.package_name.clone(),
        alias.module_name.clone(),
        alias.name.clone().unwrap(),
    )
}

fn supports_local_replay(module: &SurfaceModule) -> bool {
    // Handler-clause and module-value contributors still have no scoped
    // owner model. Do not guess at an incomplete closure.
    module.handlers.is_empty()
        && module.module_values.is_empty()
        && module.invalid_names.is_empty()
        && !module
            .functions
            .iter()
            .any(|function| function.kind != FunctionKind::Function)
}

struct Ownership {
    ast_by_key: BTreeMap<FunctionKey, usize>,
    starts: BTreeMap<ExplicitCallSite, usize>,
    signature_by_key: BTreeMap<FunctionKey, usize>,
    aliases_by_declaration: BTreeMap<FunctionKey, Vec<usize>>,
    publications_by_declaration: BTreeMap<FunctionKey, Vec<usize>>,
}

impl Ownership {
    fn new(
        module: &SurfaceModule,
        functions: &[FunctionSignature],
        declaration_count: usize,
    ) -> Option<Self> {
        let mut ownership = Self {
            ast_by_key: BTreeMap::new(),
            starts: BTreeMap::new(),
            signature_by_key: BTreeMap::new(),
            aliases_by_declaration: BTreeMap::new(),
            publications_by_declaration: BTreeMap::new(),
        };
        ownership.index_functions(module)?;
        ownership.index_signatures(&functions[..declaration_count])?;
        ownership.index_publications(module, &functions[declaration_count..])?;
        Some(ownership)
    }

    fn index_functions(&mut self, module: &SurfaceModule) -> Option<()> {
        for (index, function) in module.functions.iter().enumerate() {
            let name = function.name.clone()?;
            let key = (
                function.package_name.clone(),
                function.module_name.clone(),
                name,
            );
            if self.ast_by_key.insert(key, index).is_some()
                || self
                    .starts
                    .insert(ExplicitCallSite::function_start(function), index)
                    .is_some()
            {
                return None;
            }
        }
        Some(())
    }

    fn index_signatures(&mut self, functions: &[FunctionSignature]) -> Option<()> {
        for (index, signature) in functions.iter().enumerate() {
            if let Some(declaration) = &signature.alias_declaration {
                self.aliases_by_declaration
                    .entry(key(declaration))
                    .or_default()
                    .push(index);
            }
            if self
                .signature_by_key
                .insert(key(signature), index)
                .is_some()
            {
                return None;
            }
        }
        Some(())
    }

    fn index_publications(
        &mut self,
        module: &SurfaceModule,
        aliases: &[FunctionSignature],
    ) -> Option<()> {
        let mut sources = BTreeMap::new();
        for (index, alias) in module.aliases.iter().enumerate() {
            if alias.kind == PublicAliasKind::Function {
                let name = alias.name.clone()?;
                let key = (alias.package_name.clone(), alias.module_name.clone(), name);
                if sources.insert(key, index).is_some() {
                    return None;
                }
            }
        }
        for alias in aliases {
            // Only signatures admitted by the normal publication gate arrive
            // here. Resolve every reexport to its terminal immutable input or
            // source owner, never to a previously published signature clone.
            let declaration = key(alias.alias_declaration.as_deref()?);
            self.signature_by_key.get(&declaration)?;
            if self.signature_by_key.contains_key(&key(alias)) {
                return None;
            }
            let source = *sources.get(&key(alias))?;
            self.publications_by_declaration
                .entry(declaration)
                .or_default()
                .push(source);
        }
        Some(())
    }

    fn owner(&self, site: &ExplicitCallSite, module: &SurfaceModule) -> Option<usize> {
        let (_, &index) = self.starts.range(..=site.clone()).next_back()?;
        site.is_in_function(&module.functions[index])
            .then_some(index)
    }

    fn seed_owners<'a>(
        &self,
        seeds: &'a [PrivateTypeSeed],
        functions: &[FunctionSignature],
    ) -> Option<BTreeMap<usize, &'a PrivateTypeSeed>> {
        let mut seeded = BTreeMap::new();
        for seed in seeds {
            let owner = *self.ast_by_key.get(&key(&functions[seed.index]))?;
            seeded.insert(owner, seed);
        }
        Some(seeded)
    }
}

struct Dependencies {
    forward: Vec<BTreeSet<usize>>,
    reads: Vec<BTreeSet<usize>>,
}

impl Dependencies {
    fn new(
        module: &SurfaceModule,
        ownership: &Ownership,
        graph: &BTreeMap<FunctionKey, BTreeSet<FunctionKey>>,
        seeded: &BTreeMap<usize, &PrivateTypeSeed>,
    ) -> Option<Self> {
        let mut dependencies = Self {
            forward: vec![BTreeSet::new(); module.functions.len()],
            reads: vec![BTreeSet::new(); module.functions.len()],
        };
        for (dependency, users) in graph {
            dependencies.add_users(ownership, seeded, dependency, users)?;
        }
        if ownership
            .ast_by_key
            .keys()
            .any(|key| !graph.contains_key(key))
        {
            return None;
        }
        Some(dependencies)
    }

    fn add_users(
        &mut self,
        ownership: &Ownership,
        seeded: &BTreeMap<usize, &PrivateTypeSeed>,
        dependency: &FunctionKey,
        users: &BTreeSet<FunctionKey>,
    ) -> Option<()> {
        let signature = *ownership.signature_by_key.get(dependency)?;
        let dependency_owner = ownership.ast_by_key.get(dependency).copied();
        for user in users {
            let user = *ownership.ast_by_key.get(user)?;
            self.reads[user].insert(signature);
            // Immutable aliases from the reusable base keep their exposed
            // lookup names alongside the terminal signature. Source aliases
            // are rebuilt from the scoped publication edges instead.
            self.reads[user].extend(
                ownership
                    .aliases_by_declaration
                    .get(dependency)
                    .into_iter()
                    .flatten()
                    .copied(),
            );
            if let Some(dependency) = dependency_owner {
                self.forward[dependency].insert(user);
                // Resetting a private slot invalidates every contributor,
                // including a caller with an otherwise unchanged result.
                // Conversely a changed caller can constrain that slot.
                if seeded.contains_key(&dependency) {
                    self.forward[user].insert(dependency);
                }
            }
        }
        Some(())
    }

    fn write_closure(&self, root: usize) -> Vec<usize> {
        let mut writes = BTreeSet::from([root]);
        let mut dirty = vec![root];
        while let Some(next) = dirty.pop() {
            for &user in &self.forward[next] {
                if writes.insert(user) {
                    dirty.push(user);
                }
            }
        }
        writes.into_iter().collect()
    }
}

struct OwnerFacts {
    calls: Vec<ExplicitCallTypes>,
    witnesses: Vec<Vec<ExplicitCallSite>>,
    failures: Vec<EffectArgumentObservations>,
}

impl OwnerFacts {
    fn new(
        module: &SurfaceModule,
        ownership: &Ownership,
        calls: &ExplicitCallTypes,
        failures: &EffectArgumentObservations,
    ) -> Option<Self> {
        let owner_calls = Self::partition_calls(module, ownership, calls)?;
        let mut witnesses = vec![Vec::new(); module.functions.len()];
        for site in calls.cyclic_effect_arguments.keys() {
            witnesses[ownership.owner(site, module)?].push(site.clone());
        }
        let mut owner_failures =
            vec![EffectArgumentObservations::default(); module.functions.len()];
        for (site, arguments) in &failures.arguments {
            owner_failures[ownership.owner(site, module)?]
                .arguments
                .insert(site.clone(), arguments.clone());
        }
        Some(Self {
            calls: owner_calls,
            witnesses,
            failures: owner_failures,
        })
    }

    fn partition_calls(
        module: &SurfaceModule,
        ownership: &Ownership,
        calls: &ExplicitCallTypes,
    ) -> Option<Vec<ExplicitCallTypes>> {
        let mut owner_calls = vec![ExplicitCallTypes::default(); module.functions.len()];
        for (site, fact) in &calls.calls {
            owner_calls[ownership.owner(site, module)?]
                .calls
                .insert(site.clone(), fact.clone());
        }
        for (site, arguments) in &calls.arguments {
            owner_calls[ownership.owner(site, module)?]
                .arguments
                .insert(site.clone(), arguments.clone());
        }
        for (site, arguments) in &calls.recoverable_arguments {
            owner_calls[ownership.owner(site, module)?]
                .recoverable_arguments
                .insert(site.clone(), arguments.clone());
        }
        Some(owner_calls)
    }
}

struct ScopedSnapshot {
    signatures: BTreeSet<usize>,
    calls: ExplicitCallTypes,
    witnesses: Vec<ExplicitCallSite>,
    failures: EffectArgumentObservations,
}

impl ScopedSnapshot {
    fn new(calls: &ExplicitCallTypes) -> Self {
        Self {
            signatures: BTreeSet::new(),
            calls: ExplicitCallTypes {
                local_annotations: calls.local_annotations.clone(),
                annotation_effects: calls.annotation_effects.clone(),
                ..Default::default()
            },
            witnesses: Vec::new(),
            failures: EffectArgumentObservations::default(),
        }
    }
}

fn include_signature(
    scoped_calls: &mut ExplicitCallTypes,
    calls: &ExplicitCallTypes,
    key: &FunctionKey,
) {
    if calls.inferred_declarations.contains(key) {
        scoped_calls.inferred_declarations.insert(key.clone());
    }
    if let Some(caller) = calls.recursive_callers.get(key) {
        scoped_calls
            .recursive_callers
            .insert(key.clone(), caller.clone());
    }
    if let Some(scheme) = calls.joint_schemes.get(key) {
        scoped_calls
            .joint_schemes
            .insert(key.clone(), scheme.clone());
    }
}

// Lookup spelling is needed only to prune duplicate immutable inputs. The
// dependency graph, not this conservative syntactic set, determines ownership.
fn lookup_names(module: &SurfaceModule, writes: &[usize]) -> BTreeSet<String> {
    fn expr_names(expr: &veln_ast::Expr, names: &mut BTreeSet<String>) {
        if let veln_ast::ExprKind::NamePath { segments, .. } = &expr.kind {
            names.extend(segments.last().cloned());
        }
        expr.for_each_child(&mut |child| expr_names(child, names));
    }
    fn body_names(body: &[veln_ast::BodyLine], names: &mut BTreeSet<String>) {
        for line in body {
            match &line.kind {
                veln_ast::BodyLineKind::Let { expr, .. }
                | veln_ast::BodyLineKind::Expr { expr } => expr_names(expr, names),
                veln_ast::BodyLineKind::Defer { body, .. } => body_names(body, names),
            }
        }
    }
    let mut names = BTreeSet::new();
    for &write in writes {
        let function = &module.functions[write];
        body_names(&function.body, &mut names);
        for contract in &function.contracts {
            names.extend(
                contract
                    .text
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    names
}

struct PublicationInputs {
    signature_indices: Vec<usize>,
    read_aliases: Vec<(usize, veln_ast::PublicAlias)>,
    publications: BTreeSet<usize>,
}

struct RegionInputs<'a> {
    module: &'a SurfaceModule,
    functions: &'a [FunctionSignature],
    calls: &'a ExplicitCallTypes,
    ownership: &'a Ownership,
    dependencies: &'a Dependencies,
    seeded: &'a BTreeMap<usize, &'a PrivateTypeSeed>,
    facts: &'a OwnerFacts,
}

impl RegionInputs<'_> {
    fn build(&self, writes: &[usize]) -> Option<Region> {
        let mut scoped = ScopedSnapshot::new(self.calls);
        for &write in writes {
            self.include_write(&mut scoped, write)?;
        }
        let PublicationInputs {
            signature_indices,
            read_aliases,
            publications,
        } = self.publication_inputs(writes, scoped.signatures);
        let seeds = self.signature_metadata(writes, &signature_indices, &mut scoped.calls);
        for (terminal, alias) in &read_aliases {
            include_signature(
                &mut scoped.calls,
                self.calls,
                &key(&self.functions[*terminal]),
            );
            include_signature(&mut scoped.calls, self.calls, &publication_key(alias));
        }
        for &alias in &publications {
            include_signature(
                &mut scoped.calls,
                self.calls,
                &publication_key(&self.module.aliases[alias]),
            );
        }
        Some(Region {
            module: self.scoped_module(writes, &publications),
            seeds,
            failures: scoped.failures,
            signature_indices,
            read_aliases,
            calls: scoped.calls,
            witness_sites: scoped.witnesses,
        })
    }

    fn include_write(&self, scoped: &mut ScopedSnapshot, write: usize) -> Option<()> {
        let function = &self.module.functions[write];
        let key = (
            function.package_name.clone(),
            function.module_name.clone(),
            function.name.clone()?,
        );
        scoped
            .signatures
            .insert(*self.ownership.signature_by_key.get(&key)?);
        scoped
            .signatures
            .extend(self.dependencies.reads[write].iter().copied());
        scoped
            .calls
            .calls
            .extend(self.facts.calls[write].calls.clone());
        scoped
            .calls
            .arguments
            .extend(self.facts.calls[write].arguments.clone());
        scoped
            .calls
            .recoverable_arguments
            .extend(self.facts.calls[write].recoverable_arguments.clone());
        scoped
            .witnesses
            .extend(self.facts.witnesses[write].iter().cloned());
        scoped.failures.extend(self.facts.failures[write].clone());
        Some(())
    }

    fn signature_metadata(
        &self,
        writes: &[usize],
        signature_indices: &[usize],
        scoped_calls: &mut ExplicitCallTypes,
    ) -> Vec<PrivateTypeSeed> {
        let mut seeds = Vec::new();
        for (local, &global) in signature_indices.iter().enumerate() {
            let key = key(&self.functions[global]);
            include_signature(scoped_calls, self.calls, &key);
            if let Some(&ast) = self.ownership.ast_by_key.get(&key)
                && writes.binary_search(&ast).is_ok()
                && let Some(seed) = self.seeded.get(&ast)
            {
                let mut seed = (*seed).clone();
                seed.index = local;
                seeds.push(seed);
            }
        }
        seeds
    }

    fn publication_inputs(
        &self,
        writes: &[usize],
        signatures: BTreeSet<usize>,
    ) -> PublicationInputs {
        if self.ownership.publications_by_declaration.is_empty() {
            return PublicationInputs {
                signature_indices: signatures.into_iter().collect(),
                read_aliases: Vec::new(),
                publications: BTreeSet::new(),
            };
        }
        let names = lookup_names(self.module, writes);
        let mut inputs = Vec::new();
        let mut read_aliases = Vec::new();
        let mut publications = BTreeSet::new();
        for global in signatures {
            let signature = &self.functions[global];
            let key = key(signature);
            let aliases = self.ownership.publications_by_declaration.get(&key);
            let written = self
                .ownership
                .ast_by_key
                .get(&key)
                .is_some_and(|owner| writes.binary_search(owner).is_ok());
            if written {
                // Mutable terminals republish their complete admitted chains
                // after each inference wave, never from a stale alias clone.
                publications.extend(aliases.into_iter().flatten().copied());
                inputs.push(global);
                continue;
            }
            let mut aliased = false;
            for &alias in aliases.into_iter().flatten() {
                let alias = &self.module.aliases[alias];
                if alias.name.as_ref().is_some_and(|name| names.contains(name)) {
                    read_aliases.push((global, alias.clone()));
                    aliased = true;
                }
            }
            // An immutable source alias is a lookup input, just like an alias
            // from the reusable base. Keep the terminal too if it is directly
            // named. Leaf-name matching is deliberately conservative across
            // owners and lexical shadows; it can only add immutable inputs.
            if !aliased || names.contains(&signature.name) {
                inputs.push(global);
            }
        }
        PublicationInputs {
            signature_indices: inputs,
            read_aliases,
            publications,
        }
    }

    fn scoped_module(&self, writes: &[usize], aliases: &BTreeSet<usize>) -> SurfaceModule {
        SurfaceModule {
            module: self.module.module.clone(),
            uses: self.module.uses.clone(),
            aliases: aliases
                .iter()
                .map(|&index| self.module.aliases[index].clone())
                .collect(),
            effects: self.module.effects.clone(),
            handlers: Vec::new(),
            types: self.module.types.clone(),
            schemas: self.module.schemas.clone(),
            module_values: Vec::new(),
            functions: writes
                .iter()
                .map(|&index| self.module.functions[index].clone())
                .collect(),
            invalid_names: Vec::new(),
        }
    }
}

impl Plan {
    pub(super) fn new(
        inference: &coupled::Inference<'_>,
        functions: &mut Vec<FunctionSignature>,
        handlers: &mut [HandlerSignature],
        calls: &Arc<ExplicitCallTypes>,
        candidates: &[(ExplicitCallSite, CyclicEffectArgument)],
        failures: &EffectArgumentObservations,
    ) -> Option<Self> {
        let module = inference.module;
        if !supports_local_replay(module) {
            return None;
        }
        #[cfg(test)]
        crate::types::effect_inference_counters::record_coupled_replay_plan_functions(
            module.functions.len(),
        );
        // Prepare publication once for dependency discovery, not once per
        // candidate. Temporary aliases are never snapshot indices: each trial
        // republishes its admitted edges from the current terminal signature.
        let declaration_count = functions.len();
        append_publishable_aliases(module, functions, inference.validation_environment);
        let plan = Self::with_publications(
            inference,
            functions,
            handlers,
            calls,
            candidates,
            failures,
            declaration_count,
        );
        functions.truncate(declaration_count);
        plan
    }

    #[allow(clippy::too_many_arguments)]
    fn with_publications(
        inference: &coupled::Inference<'_>,
        functions: &mut [FunctionSignature],
        handlers: &mut [HandlerSignature],
        calls: &Arc<ExplicitCallTypes>,
        candidates: &[(ExplicitCallSite, CyclicEffectArgument)],
        failures: &EffectArgumentObservations,
        declaration_count: usize,
    ) -> Option<Self> {
        let module = inference.module;
        let ownership = Ownership::new(module, functions, declaration_count)?;
        let graph = callable_replay_dependencies(
            module,
            functions,
            &inference.declarations.effects,
            handlers,
            inference.inference_adts.clone(),
            inference.validation_environment,
            calls,
        )?;
        let seeded = ownership.seed_owners(&inference.seeds, functions)?;
        let dependencies = Dependencies::new(module, &ownership, &graph, &seeded)?;
        let facts = OwnerFacts::new(module, &ownership, calls, failures)?;
        let inputs = RegionInputs {
            module,
            functions,
            calls,
            ownership: &ownership,
            dependencies: &dependencies,
            seeded: &seeded,
            facts: &facts,
        };
        Self::from_candidates(&inputs, candidates)
    }

    fn from_candidates(
        inputs: &RegionInputs<'_>,
        candidates: &[(ExplicitCallSite, CyclicEffectArgument)],
    ) -> Option<Self> {
        let mut plan = Self {
            regions: Vec::new(),
            by_site: HashMap::new(),
        };
        let mut region_by_writes = BTreeMap::new();
        let mut region_by_root = HashMap::new();
        for (site, _) in candidates {
            let root = inputs.ownership.owner(site, inputs.module)?;
            let region_index = if let Some(&region) = region_by_root.get(&root) {
                region
            } else {
                let writes = inputs.dependencies.write_closure(root);
                let region_index = if let Some(&region) = region_by_writes.get(&writes) {
                    region
                } else {
                    let scoped = inputs.build(&writes)?;
                    let region = plan.regions.len();
                    plan.regions.push(scoped);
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
                self.signature_indices.len() + self.read_aliases.len(),
            );
            crate::types::effect_inference_counters::record_coupled_replay_witness_entries(
                self.witness_sites.len(),
            );
        }
        let mut signatures = self
            .signature_indices
            .iter()
            .map(|&index| functions[index].clone())
            .collect::<Vec<_>>();
        signatures.extend(self.read_aliases.iter().map(|(index, alias)| {
            // Refresh read aliases at the epoch boundary too: another accepted
            // release can have changed this terminal since plan construction.
            let terminal = &functions[*index];
            FunctionSignature {
                name: alias.name.clone().unwrap(),
                module_name: alias.module_name.clone(),
                package_name: alias.package_name.clone(),
                visibility: Visibility::Public,
                node_id: alias.node_id,
                span: alias.span.clone(),
                alias_declaration: Some(Arc::new(terminal.clone())),
                ..terminal.clone()
            }
        }));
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
