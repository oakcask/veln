use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use veln_ast::{PublicAliasKind, ResolvedImportOwner, SurfaceModule, UseDecl, Visibility};
use veln_source::SourceSpan;

use crate::name_recovery::normal_use_decls;
use crate::semantic_model::Type;
use crate::source_less_names::InvalidStandardSymbolCase;

use super::aliases::{ResolvedTypeAliases, descriptor_for_alias_target, type_alias_descriptors};
use super::{
    AdtDeclarationFacts, AdtRegistry, ConsistentImportedDescriptorCandidate, DescriptorKey,
    ImportOwners, ImportedDescriptorCandidateIndexes, ImportedDescriptorCandidates,
    QualifiedImportModules, QualifiedRecoveryModules, TypeAliasDeclarationIdentity,
    VariantDeclarationOrder, VariantDescriptorKey, descriptor_identity,
};
use crate::adt::descriptors::AdtDescriptor;
use crate::adt::lookup_validation::{
    companion_access_targets, source_descriptor, validate_adt_lookup_descriptors,
};

struct RegistryIndexes {
    variant_declaration_orders: Vec<Arc<VariantDeclarationOrder>>,
    descriptors_by_type_name: HashMap<String, Vec<usize>>,
    descriptors_by_source_identity: HashMap<(Option<String>, Option<String>, String), Vec<usize>>,
    descriptors_by_identity: HashMap<String, Vec<usize>>,
    variants_by_name: HashMap<String, Vec<(usize, usize)>>,
    variants_by_descriptor: HashMap<DescriptorKey, HashMap<String, Option<usize>>>,
}

type ParameterVarianceKey = (String, usize);
type TargetVariance = (String, Vec<crate::adt::variance::Variance>);
type ParameterVarianceIndex =
    HashMap<String, HashMap<usize, Option<Vec<crate::adt::variance::Variance>>>>;

fn extended_companion_targets(
    base: &AdtRegistry,
    module: &SurfaceModule,
) -> BTreeMap<String, String> {
    let mut targets = base.companion_access_targets.clone();
    targets.extend(companion_access_targets(module));
    targets
}

impl RegistryIndexes {
    fn from_descriptors(descriptors: &[AdtDescriptor]) -> Self {
        let mut indexes = Self {
            variant_declaration_orders: variant_declaration_orders(descriptors),
            descriptors_by_type_name: HashMap::new(),
            descriptors_by_source_identity: HashMap::new(),
            descriptors_by_identity: HashMap::new(),
            variants_by_name: HashMap::new(),
            variants_by_descriptor: HashMap::new(),
        };
        for (descriptor_index, descriptor) in descriptors.iter().enumerate() {
            indexes.index_descriptor(descriptor_index, descriptor);
        }
        indexes.sort_identity_candidates(descriptors);
        indexes
    }

    fn index_descriptor(&mut self, descriptor_index: usize, descriptor: &AdtDescriptor) {
        self.descriptors_by_type_name
            .entry(descriptor.type_name.clone())
            .or_default()
            .push(descriptor_index);
        self.descriptors_by_source_identity
            .entry(descriptor_identity(descriptor))
            .or_default()
            .push(descriptor_index);
        self.descriptors_by_identity
            .entry(descriptor.identity())
            .or_default()
            .push(descriptor_index);
        for (variant_index, variant) in descriptor.variants.iter().enumerate() {
            self.variants_by_name
                .entry(variant.name.clone())
                .or_default()
                .push((descriptor_index, variant_index));
            self.variants_by_descriptor
                .entry(DescriptorKey::new(descriptor))
                .or_default()
                .entry(variant.name.clone())
                .and_modify(|unique_index| *unique_index = None)
                .or_insert(Some(variant_index));
        }
    }

    fn sort_identity_candidates(&mut self, descriptors: &[AdtDescriptor]) {
        for indices in self.descriptors_by_identity.values_mut() {
            indices.sort_by_key(|index| descriptors[*index].nominal_identity.is_some());
        }
    }
}

fn variant_declaration_orders(descriptors: &[AdtDescriptor]) -> Vec<Arc<VariantDeclarationOrder>> {
    descriptors
        .iter()
        .map(|descriptor| {
            let names = descriptor
                .variants
                .iter()
                .map(|variant| variant.name.clone())
                .collect::<Vec<_>>();
            let ranks = names
                .iter()
                .enumerate()
                .map(|(rank, name)| (name.clone(), rank))
                .collect();
            let coverage_cases = descriptor
                .variants
                .iter()
                .map(|variant| variant.coverage_case.clone())
                .collect();
            Arc::new(VariantDeclarationOrder {
                names,
                coverage_cases,
                ranks,
            })
        })
        .collect()
}

impl AdtRegistry {
    pub(in crate::adt) fn from_parts(
        descriptors: Vec<AdtDescriptor>,
        companion_access_targets: BTreeMap<String, String>,
    ) -> Self {
        let annotation_types = descriptors
            .iter()
            .filter_map(|descriptor| {
                if descriptor.module_name.as_deref() != Some("std::prelude") {
                    return None;
                }
                let ty = match descriptor.type_name.as_str() {
                    "WallTime" => Type::wall_time(),
                    "SourceLocation" => Type::source_location(),
                    _ => return None,
                };
                Some((descriptor_identity(descriptor), ty))
            })
            .collect();
        let mut registry = Self::from_parts_with_annotation_types(
            descriptors,
            companion_access_targets,
            annotation_types,
        );
        registry.rebuild_shared_imported_descriptor_indexes();
        registry.mark_declarations_reusable();
        registry
    }

    fn from_parts_with_annotation_types(
        mut descriptors: Vec<AdtDescriptor>,
        companion_access_targets: BTreeMap<String, String>,
        annotation_types: BTreeMap<(Option<String>, Option<String>, String), Type>,
    ) -> Self {
        crate::adt::variance::normalize_parameter_variance_arity(&mut descriptors);
        let RegistryIndexes {
            variant_declaration_orders,
            descriptors_by_type_name,
            descriptors_by_source_identity,
            descriptors_by_identity,
            variants_by_name,
            variants_by_descriptor,
        } = RegistryIndexes::from_descriptors(&descriptors);
        let declarations = Arc::new(AdtDeclarationFacts {
            extension_ready: false,
            descriptors,
            variant_declaration_orders,
            descriptors_by_type_name,
            descriptors_by_source_identity,
            descriptors_by_identity,
            imported_descriptors_by_type: HashMap::new(),
            imported_descriptors_by_type_arity: HashMap::new(),
            consistent_imported_descriptors_by_type: HashMap::new(),
            consistent_imported_descriptors_by_type_arity: HashMap::new(),
            imported_descriptor_targets_by_type: HashMap::new(),
            imported_descriptor_targets_by_type_arity: HashMap::new(),
            parameter_variances_by_identity: HashMap::new(),
            variants_by_name,
            variants_by_descriptor,
            annotation_types,
            type_alias_identities: BTreeSet::new(),
            type_alias_exposure_segments: Vec::new(),
            type_alias_exposure_paths: BTreeMap::new(),
            resolved_type_alias_declarations: BTreeSet::new(),
            declaration_spans: HashMap::new(),
            variant_declaration_spans: HashMap::new(),
            quarantined_type_identities: HashSet::new(),
        });
        let mut registry = Self::with_declarations(declarations, companion_access_targets);
        registry.rebuild_parameter_variance_index();
        registry.mark_declarations_reusable();
        registry
    }

    fn with_declarations(
        declarations: Arc<AdtDeclarationFacts>,
        companion_access_targets: BTreeMap<String, String>,
    ) -> Self {
        let local_descriptor_start = declarations.descriptors.len();
        Self {
            declarations,
            companion_access_targets,
            qualified_import_modules: HashMap::new(),
            qualified_import_recovery_modules: HashMap::new(),
            bare_import_targets_by_owner: HashMap::new(),
            unique_imported_descriptor_cache: Arc::new(std::sync::Mutex::new(HashMap::new())),
            consistent_imported_descriptor_cache: Arc::new(std::sync::Mutex::new(HashMap::new())),
            source_import_indexes_ready: false,
            source_import_count: 0,
            import_owner_scope: Arc::from([]),
            import_owners: Arc::new(ImportOwners::default()),
            local_descriptor_start,
        }
    }

    #[cfg(test)]
    pub(crate) fn from_validated_parts_for_test(
        descriptors: Vec<AdtDescriptor>,
        companion_access_targets: BTreeMap<String, String>,
    ) -> Result<Self, InvalidStandardSymbolCase> {
        validate_adt_lookup_descriptors("adt", &descriptors)?;
        Ok(Self::from_parts(descriptors, companion_access_targets))
    }

    pub(crate) fn from_validated_source_less_descriptors(
        descriptors: Vec<AdtDescriptor>,
    ) -> Result<Self, InvalidStandardSymbolCase> {
        validate_adt_lookup_descriptors("adt", &descriptors)?;
        Ok(Self::from_parts(descriptors, Default::default()))
    }

    pub(crate) fn from_module_with_base(module: &SurfaceModule, base: &Self) -> Self {
        if let Some(registry) = Self::reuse_declarations_for_type_free_module(module, base) {
            return registry;
        }
        let mut descriptors = base.descriptors.clone();
        let source_descriptors = module
            .types
            .iter()
            .filter_map(source_descriptor)
            .collect::<Vec<_>>();
        remove_replaced_standard_descriptors(module, &source_descriptors, &mut descriptors);

        let mut annotation_types = base.annotation_types.clone();
        extend_source_annotation_types(&source_descriptors, &mut annotation_types);

        let local_descriptor_start = descriptors.len();
        descriptors.extend(source_descriptors);
        let ResolvedTypeAliases {
            descriptors: aliases,
            declarations: resolved_alias_declarations,
            exposure_segments: type_alias_exposure_segments,
            exposure_paths: type_alias_exposure_paths,
        } = type_alias_descriptors(
            module,
            &descriptors,
            &base.type_alias_exposure_segments,
            &base.type_alias_exposure_paths,
        );
        let mut type_alias_identities = base.type_alias_identities.clone();
        type_alias_identities.extend(aliases.iter().map(DescriptorKey::new));
        let mut resolved_type_alias_declarations = base.resolved_type_alias_declarations.clone();
        resolved_type_alias_declarations.extend(resolved_alias_declarations);
        extend_alias_annotation_types(module, &descriptors, &mut annotation_types);

        let source_descriptors = descriptors.split_off(local_descriptor_start);
        descriptors.extend(aliases);
        let source_descriptor_start = descriptors.len();
        descriptors.extend(source_descriptors);
        let mut registry = Self::from_parts_with_annotation_types(
            descriptors,
            extended_companion_targets(base, module),
            annotation_types,
        );
        registry.declarations_mut().type_alias_exposure_segments = type_alias_exposure_segments;
        registry.declarations_mut().type_alias_exposure_paths = type_alias_exposure_paths;
        registry.rebuild_shared_imported_descriptor_indexes();
        registry.finish_source_registry(
            base,
            module,
            local_descriptor_start,
            source_descriptor_start,
            type_alias_identities,
            resolved_type_alias_declarations,
        );
        registry
    }

    fn reuse_declarations_for_type_free_module(
        module: &SurfaceModule,
        base: &Self,
    ) -> Option<Self> {
        if !module.types.is_empty()
            || !module.aliases.is_empty()
            || !base.declarations.extension_ready
        {
            return None;
        }
        let mut registry = Self::with_declarations(
            base.declarations.clone(),
            extended_companion_targets(base, module),
        );
        registry.finish_import_scope(base, module, base.descriptors.len());
        Some(registry)
    }

    fn finish_source_registry(
        &mut self,
        base: &Self,
        module: &SurfaceModule,
        local_descriptor_start: usize,
        source_descriptor_start: usize,
        type_alias_identities: BTreeSet<DescriptorKey>,
        resolved_type_alias_declarations: BTreeSet<TypeAliasDeclarationIdentity>,
    ) {
        self.declarations_mut().type_alias_identities = type_alias_identities;
        self.declarations_mut().resolved_type_alias_declarations = resolved_type_alias_declarations;
        self.extend_source_declaration_spans(base, module);
        self.declarations_mut().quarantined_type_identities =
            base.quarantined_type_identities.clone();
        self.finish_import_scope(base, module, local_descriptor_start);
        let uses = self.import_scope();
        let resolved_constructor_uses =
            self.resolved_source_constructor_uses(&uses, source_descriptor_start);
        self.canonicalize_source_payload_types(&uses, source_descriptor_start);
        let alias_variance_targets = self
            .type_alias_exposure_paths
            .iter()
            .filter(|(identity, _)| self.type_alias_identities.contains(*identity))
            .map(|(identity, path)| (identity.clone(), path.terminal.identity()))
            .collect();
        crate::adt::variance::infer_source_parameter_variances(
            &mut self.declarations_mut().descriptors,
            source_descriptor_start,
            &alias_variance_targets,
            &resolved_constructor_uses,
        );
        self.rebuild_parameter_variance_index();
        self.mark_declarations_reusable();
    }

    fn extend_source_declaration_spans(&mut self, base: &Self, module: &SurfaceModule) {
        self.declarations_mut().declaration_spans = base.declaration_spans.clone();
        self.declarations_mut()
            .declaration_spans
            .extend(source_declaration_spans(module));
        self.declarations_mut().variant_declaration_spans = base.variant_declaration_spans.clone();
        self.declarations_mut()
            .variant_declaration_spans
            .extend(source_variant_declaration_spans(module));
    }

    fn finish_import_scope(
        &mut self,
        base: &Self,
        module: &SurfaceModule,
        local_descriptor_start: usize,
    ) {
        let mut uses = normal_use_decls(module);
        uses.extend(base.import_owner_scope.iter().cloned());
        let uses: Arc<[UseDecl]> = uses.into();
        self.qualified_import_modules = qualified_import_modules(&uses);
        self.qualified_import_recovery_modules =
            qualified_import_recovery_modules(&self.qualified_import_modules);
        self.bind_import_owner_scope(uses);
        self.local_descriptor_start = local_descriptor_start;
    }

    pub(super) fn rebuild_imported_descriptor_indexes(&mut self) {
        let uses = Arc::clone(&self.import_owner_scope);
        self.bare_import_targets_by_owner = bare_import_targets_by_owner(&uses);
        self.unique_imported_descriptor_cache = Arc::new(std::sync::Mutex::new(HashMap::new()));
        self.consistent_imported_descriptor_cache = Arc::new(std::sync::Mutex::new(HashMap::new()));
        record_imported_descriptor_index_retained(self.imported_descriptor_retained_entries());
        self.source_import_indexes_ready = true;
        self.source_import_count = uses.len();
    }

    pub(super) fn rebuild_shared_imported_descriptor_indexes(&mut self) {
        let candidates = self.imported_descriptor_candidates();
        let declarations = self.declarations_mut();
        declarations.imported_descriptors_by_type = candidates.any_arity;
        declarations.imported_descriptors_by_type_arity = candidates.exact_arity;
        declarations.consistent_imported_descriptors_by_type = candidates.consistent_any_arity;
        declarations.consistent_imported_descriptors_by_type_arity =
            candidates.consistent_exact_arity;
        declarations.imported_descriptor_targets_by_type = candidates.targets_by_type;
        declarations.imported_descriptor_targets_by_type_arity = candidates.targets_by_type_arity;
        record_imported_descriptor_index_retained(self.imported_descriptor_retained_entries());
    }

    fn resolved_source_constructor_uses(
        &self,
        uses: &[UseDecl],
        source_descriptor_start: usize,
    ) -> BTreeSet<crate::adt::variance::ResolvedConstructorUse> {
        let mut resolved = BTreeSet::new();
        for (descriptor_index, descriptor) in self
            .descriptors
            .iter()
            .enumerate()
            .skip(source_descriptor_start)
        {
            for variant in &descriptor.variants {
                for field in &variant.payload_fields {
                    let crate::adt::descriptors::AdtPayloadType::Concrete(ty) = &field.ty else {
                        continue;
                    };
                    let mut work = vec![ty];
                    while let Some(ty) = work.pop() {
                        match ty {
                            Type::InferenceSlot(_) | Type::RecoverySlot(_) => {}
                            Type::Named { name, args, .. }
                            | Type::VariantRefinement { name, args, .. } => {
                                if let Some(target) = self.unique_descriptor_for_type_path_in_owner(
                                    name,
                                    args.len(),
                                    descriptor.module_name.as_deref(),
                                    descriptor.package_name.as_deref(),
                                    uses,
                                ) {
                                    resolved.insert(crate::adt::variance::ResolvedConstructorUse {
                                        owner_descriptor_index: descriptor_index,
                                        name: target.type_name.clone(),
                                        identity: target.identity(),
                                        arity: args.len(),
                                    });
                                }
                                work.extend(args.iter().rev());
                            }
                            Type::Record(fields) => {
                                work.extend(fields.iter().rev().map(|(_, field)| field));
                            }
                            Type::Function {
                                params,
                                variadic,
                                return_type,
                                ..
                            } => {
                                work.push(return_type);
                                if let Some(variadic) = variadic {
                                    work.push(variadic);
                                }
                                work.extend(params.iter().rev());
                            }
                            Type::Unknown => {}
                        }
                    }
                }
            }
        }
        resolved
    }

    fn canonicalize_source_payload_types(
        &mut self,
        uses: &[UseDecl],
        source_descriptor_start: usize,
    ) {
        if source_descriptor_start == self.descriptors.len() {
            return;
        }
        let lookup = self.clone();
        let no_quarantined_uses = Vec::new();
        let no_effects = Vec::new();
        let no_effect_access_targets = BTreeMap::new();
        for descriptor in &mut self.declarations_mut().descriptors[source_descriptor_start..] {
            for variant in &mut descriptor.variants {
                for field in &mut variant.payload_fields {
                    let crate::adt::descriptors::AdtPayloadType::Concrete(ty) = &mut field.ty
                    else {
                        continue;
                    };
                    *ty = crate::types::canonicalize_type_effects_in_owner(
                        ty.clone(),
                        uses,
                        &no_quarantined_uses,
                        descriptor.module_name.as_deref(),
                        descriptor.package_name.as_deref(),
                        &no_effects,
                        &lookup,
                        &no_effect_access_targets,
                    );
                }
            }
        }
    }

    pub(crate) fn descriptors(&self) -> &[AdtDescriptor] {
        &self.descriptors
    }

    pub(crate) fn annotation_type_for_descriptor(
        &self,
        descriptor: &AdtDescriptor,
    ) -> Option<&Type> {
        self.annotation_types.get(&descriptor_identity(descriptor))
    }

    pub(crate) fn standard_subset(&self, module_names: &BTreeSet<String>) -> Self {
        let descriptors = self
            .descriptors
            .iter()
            .filter(|descriptor| selected_module(descriptor.module_name.as_deref(), module_names))
            .cloned()
            .collect();
        let companion_access_targets = retained_companion_access_targets(self, module_names);
        let annotation_types = self
            .annotation_types
            .iter()
            .filter(|((_, module_name, _), _)| {
                selected_module(module_name.as_deref(), module_names)
            })
            .map(|(identity, ty)| (identity.clone(), ty.clone()))
            .collect();
        let mut registry = Self::from_parts_with_annotation_types(
            descriptors,
            companion_access_targets,
            annotation_types,
        );
        registry.finish_standard_subset(self, module_names);
        registry
    }

    fn finish_standard_subset(&mut self, source: &Self, module_names: &BTreeSet<String>) {
        self.declarations_mut().type_alias_identities =
            retained_type_alias_identities(source, module_names);
        self.declarations_mut().type_alias_exposure_segments =
            source.type_alias_exposure_segments.clone();
        self.declarations_mut().type_alias_exposure_paths = source
            .type_alias_exposure_paths
            .iter()
            .filter(|(identity, _)| selected_module(identity.module_name.as_deref(), module_names))
            .map(|(identity, path)| (identity.clone(), path.clone()))
            .collect();
        self.declarations_mut().resolved_type_alias_declarations = source
            .resolved_type_alias_declarations
            .iter()
            .filter(|identity| selected_module(identity.module_name.as_deref(), module_names))
            .cloned()
            .collect();
        self.declarations_mut().declaration_spans = retained_declaration_spans(source, self);
        self.declarations_mut().variant_declaration_spans =
            retained_variant_declaration_spans(source, self);
        self.declarations_mut().quarantined_type_identities =
            source.quarantined_type_identities.clone();
        self.rebuild_shared_imported_descriptor_indexes();
        self.rebuild_parameter_variance_index();
    }

    pub(super) fn rebuild_parameter_variance_index(&mut self) {
        let (direct, named_aliases) = self.parameter_variance_candidates();
        let mut index = self.direct_parameter_variance_index(direct);
        let named_aliases = target_variance_index(named_aliases);
        let exposed_aliases = target_variance_index(self.exposed_alias_variance_candidates());
        extend_missing_alias_variances(&mut index, &named_aliases, &exposed_aliases);
        self.declarations_mut().parameter_variances_by_identity =
            group_parameter_variances_by_identity(index);
    }

    fn parameter_variance_candidates(
        &self,
    ) -> (
        HashMap<ParameterVarianceKey, Vec<usize>>,
        HashMap<ParameterVarianceKey, Vec<TargetVariance>>,
    ) {
        let mut direct = HashMap::<ParameterVarianceKey, Vec<usize>>::new();
        let mut named_aliases = HashMap::<ParameterVarianceKey, Vec<TargetVariance>>::new();
        for (index, descriptor) in self.descriptors.iter().enumerate() {
            #[cfg(test)]
            super::parameter_variance_lookup_counters::record_build_candidate_scan();
            let arity = descriptor.type_parameters.len();
            if descriptor.parameter_variances.len() != arity {
                continue;
            }
            direct
                .entry((descriptor.identity(), arity))
                .or_default()
                .push(index);
            if descriptor.nominal_identity.is_some() {
                named_aliases
                    .entry((descriptor.declaration_identity(), arity))
                    .or_default()
                    .push((
                        descriptor.identity(),
                        descriptor.parameter_variances.clone(),
                    ));
            }
        }
        (direct, named_aliases)
    }

    fn direct_parameter_variance_index(
        &self,
        candidates_by_key: HashMap<ParameterVarianceKey, Vec<usize>>,
    ) -> HashMap<ParameterVarianceKey, Option<Vec<crate::adt::variance::Variance>>> {
        let mut index = HashMap::new();
        for (key, candidates) in candidates_by_key {
            let canonical = candidates
                .iter()
                .copied()
                .filter(|candidate| self.is_canonical_variance_candidate(*candidate))
                .collect::<Vec<_>>();
            let variances = match canonical.as_slice() {
                [candidate] => Some(self.descriptors[*candidate].parameter_variances.clone()),
                [] => common_variances(
                    candidates
                        .iter()
                        .map(|candidate| &self.descriptors[*candidate].parameter_variances),
                ),
                _ => None,
            };
            index.insert(key, variances);
        }
        index
    }

    fn is_canonical_variance_candidate(&self, candidate: usize) -> bool {
        let descriptor = &self.descriptors[candidate];
        descriptor.nominal_identity.is_none()
            && !self
                .type_alias_identities
                .contains(&DescriptorKey::new(descriptor))
    }

    fn exposed_alias_variance_candidates(
        &self,
    ) -> HashMap<ParameterVarianceKey, Vec<TargetVariance>> {
        let mut candidates = HashMap::<ParameterVarianceKey, Vec<TargetVariance>>::new();
        for path in self.type_alias_exposure_paths.values() {
            #[cfg(test)]
            super::parameter_variance_lookup_counters::record_build_candidate_scan();
            let terminal = path.terminal.as_ref();
            let arity = terminal.type_parameters.len();
            if terminal.parameter_variances.len() != arity {
                continue;
            }
            let outer = &self.type_alias_exposure_segments[path.outer_node.segment]
                [path.outer_node.offset]
                .declaration;
            candidates
                .entry((outer.identity.clone(), arity))
                .or_default()
                .push((terminal.identity(), terminal.parameter_variances.clone()));
        }
        candidates
    }
}

fn target_variance_index(
    candidates_by_key: HashMap<ParameterVarianceKey, Vec<TargetVariance>>,
) -> HashMap<ParameterVarianceKey, Option<Vec<crate::adt::variance::Variance>>> {
    candidates_by_key
        .into_iter()
        .map(|(key, candidates)| (key, common_target_variances(candidates.iter())))
        .collect()
}

fn extend_missing_alias_variances(
    index: &mut HashMap<ParameterVarianceKey, Option<Vec<crate::adt::variance::Variance>>>,
    named_aliases: &HashMap<ParameterVarianceKey, Option<Vec<crate::adt::variance::Variance>>>,
    exposed_aliases: &HashMap<ParameterVarianceKey, Option<Vec<crate::adt::variance::Variance>>>,
) {
    for key in named_aliases.keys().chain(exposed_aliases.keys()) {
        if index.contains_key(key) {
            continue;
        }
        let variances = named_aliases
            .get(key)
            .cloned()
            .flatten()
            .or_else(|| exposed_aliases.get(key).cloned().flatten());
        index.insert(key.clone(), variances);
    }
}

fn group_parameter_variances_by_identity(
    index: HashMap<ParameterVarianceKey, Option<Vec<crate::adt::variance::Variance>>>,
) -> ParameterVarianceIndex {
    let mut by_identity = HashMap::<String, HashMap<usize, Option<Vec<_>>>>::new();
    for ((identity, arity), variances) in index {
        by_identity
            .entry(identity)
            .or_default()
            .insert(arity, variances);
    }
    by_identity
}

fn common_variances<'a>(
    mut candidates: impl Iterator<Item = &'a Vec<crate::adt::variance::Variance>>,
) -> Option<Vec<crate::adt::variance::Variance>> {
    let variances = candidates.next()?.clone();
    candidates
        .all(|candidate| candidate == &variances)
        .then_some(variances)
}

fn common_target_variances<'a>(
    mut candidates: impl Iterator<Item = &'a (String, Vec<crate::adt::variance::Variance>)>,
) -> Option<Vec<crate::adt::variance::Variance>> {
    let (identity, variances) = candidates.next()?;
    candidates
        .all(|(candidate_identity, candidate_variances)| {
            candidate_identity == identity && candidate_variances == variances
        })
        .then(|| variances.clone())
}

fn selected_module(module_name: Option<&str>, module_names: &BTreeSet<String>) -> bool {
    module_name.is_none_or(|module_name| module_names.contains(module_name))
}

fn source_declaration_spans(module: &SurfaceModule) -> HashMap<DescriptorKey, SourceSpan> {
    module
        .types
        .iter()
        .filter_map(|decl| {
            let name = decl.name.as_ref()?;
            name.as_bytes()
                .first()
                .is_some_and(u8::is_ascii_uppercase)
                .then(|| {
                    let identity = DescriptorKey {
                        package_name: decl.package_name.clone(),
                        module_name: decl.module_name.clone(),
                        type_name: name.clone(),
                        nominal_identity: None,
                        arity: decl.params.len(),
                    };
                    (identity, decl.span.clone())
                })
        })
        .collect()
}

fn source_variant_declaration_spans(
    module: &SurfaceModule,
) -> HashMap<VariantDescriptorKey, SourceSpan> {
    let mut spans = HashMap::new();
    for declaration in &module.types {
        let Some(name) = declaration.name.as_ref() else {
            continue;
        };
        if !name.as_bytes().first().is_some_and(u8::is_ascii_uppercase) {
            continue;
        }
        let descriptor = DescriptorKey {
            package_name: declaration.package_name.clone(),
            module_name: declaration.module_name.clone(),
            type_name: name.clone(),
            nominal_identity: None,
            arity: declaration.params.len(),
        };
        for variant in &declaration.variants {
            if let Some(name) = &variant.name {
                spans.insert(
                    VariantDescriptorKey {
                        descriptor: descriptor.clone(),
                        variant_name: name.clone(),
                    },
                    variant.span.clone(),
                );
            }
        }
    }
    spans
}

fn retained_declaration_spans(
    source: &AdtRegistry,
    subset: &AdtRegistry,
) -> HashMap<DescriptorKey, SourceSpan> {
    let mut retained = subset
        .descriptors
        .iter()
        .map(DescriptorKey::new)
        .collect::<BTreeSet<_>>();
    retained.extend(subset.type_alias_terminal_keys());
    source
        .declaration_spans
        .iter()
        .filter(|(identity, _)| retained.contains(*identity))
        .map(|(identity, span)| (identity.clone(), span.clone()))
        .collect()
}

fn retained_variant_declaration_spans(
    source: &AdtRegistry,
    subset: &AdtRegistry,
) -> HashMap<VariantDescriptorKey, SourceSpan> {
    let mut retained = subset
        .descriptors
        .iter()
        .map(DescriptorKey::new)
        .collect::<BTreeSet<_>>();
    retained.extend(subset.type_alias_terminal_keys());
    source
        .variant_declaration_spans
        .iter()
        .filter(|(identity, _)| retained.contains(&identity.descriptor))
        .map(|(identity, span)| (identity.clone(), span.clone()))
        .collect()
}

fn retained_companion_access_targets(
    registry: &AdtRegistry,
    module_names: &BTreeSet<String>,
) -> BTreeMap<String, String> {
    registry
        .companion_access_targets
        .iter()
        .filter(|(module, target)| {
            module_names.contains(module.as_str()) && module_names.contains(target.as_str())
        })
        .map(|(module, target)| (module.clone(), target.clone()))
        .collect()
}

fn retained_type_alias_identities(
    registry: &AdtRegistry,
    module_names: &BTreeSet<String>,
) -> BTreeSet<DescriptorKey> {
    registry
        .type_alias_identities
        .iter()
        .filter(|identity| selected_module(identity.module_name.as_deref(), module_names))
        .cloned()
        .collect()
}

fn remove_replaced_standard_descriptors(
    module: &SurfaceModule,
    source_descriptors: &[AdtDescriptor],
    descriptors: &mut Vec<AdtDescriptor>,
) {
    let standard_source_types = source_descriptors
        .iter()
        .filter(|descriptor| descriptor.has_standard_prelude_origin())
        .map(|descriptor| descriptor.type_name.as_str())
        .chain(
            module
                .aliases
                .iter()
                .filter(|alias| {
                    alias.kind == PublicAliasKind::Type
                        && alias.package_name.as_deref() == Some(veln_stdlib::PACKAGE_NAME)
                        && alias.module_name.as_deref() == Some("std::prelude")
                })
                .filter_map(|alias| alias.name.as_deref()),
        )
        .collect::<Vec<_>>();
    descriptors.retain(|descriptor| {
        matches!(descriptor.type_name.as_str(), "Option" | "Result" | "List")
            || !standard_source_types.contains(&descriptor.type_name.as_str())
    });
}

fn extend_source_annotation_types(
    source_descriptors: &[AdtDescriptor],
    annotation_types: &mut BTreeMap<(Option<String>, Option<String>, String), Type>,
) {
    for descriptor in source_descriptors {
        if descriptor.module_name.as_deref() == Some("std::prelude") {
            let ty = match descriptor.type_name.as_str() {
                "WallTime" => Type::wall_time(),
                "SourceLocation" => Type::source_location(),
                _ => continue,
            };
            annotation_types.insert(descriptor_identity(descriptor), ty);
        }
    }
}

fn extend_alias_annotation_types(
    module: &SurfaceModule,
    alias_targets: &[AdtDescriptor],
    annotation_types: &mut BTreeMap<(Option<String>, Option<String>, String), Type>,
) {
    if module.aliases.is_empty() {
        return;
    }
    let uses = normal_use_decls(module);
    for alias in &module.aliases {
        let Some(alias_name) = alias.name.as_ref() else {
            continue;
        };
        let Some(target) = descriptor_for_alias_target(
            &alias.target,
            &uses,
            alias_targets,
            alias.module_name.as_deref(),
        ) else {
            continue;
        };
        let Some(annotation_type) = annotation_types.get(&descriptor_identity(target)).cloned()
        else {
            continue;
        };
        annotation_types.insert(
            (
                alias.package_name.clone(),
                alias.module_name.clone(),
                alias_name.clone(),
            ),
            annotation_type,
        );
    }
}

fn qualified_import_modules(
    uses: &[UseDecl],
) -> HashMap<(ResolvedImportOwner, String), QualifiedImportModules> {
    let mut modules = HashMap::<(ResolvedImportOwner, String), QualifiedImportModules>::new();
    for use_decl in uses {
        for path in crate::name_recovery::use_decl_exact_paths(use_decl) {
            crate::adt::lookup_validation::record_import_path_comparison();
            modules
                .entry((use_decl.resolved_owner(), path))
                .or_default()
                .exact
                .insert({
                    let target = use_decl.resolved_target();
                    (target.package, target.module)
                });
        }
        if crate::name_recovery::use_decl_matches_implicit_import_alias(
            use_decl,
            &use_decl.alias,
            use_decl.module_name.as_deref(),
        ) {
            crate::adt::lookup_validation::record_import_path_comparison();
            modules
                .entry((use_decl.resolved_owner(), use_decl.alias.clone()))
                .or_default()
                .implicit
                .insert({
                    let target = use_decl.resolved_target();
                    (target.package, target.module)
                });
        }
    }
    modules
}

fn qualified_import_recovery_modules(
    exact: &HashMap<(ResolvedImportOwner, String), QualifiedImportModules>,
) -> HashMap<(ResolvedImportOwner, String), Vec<QualifiedRecoveryModules>> {
    let mut recovered = HashMap::<_, Vec<_>>::new();
    for ((owner, module_path), modules) in exact {
        recovered
            .entry((owner.clone(), normalized_qualified_path(module_path)))
            .or_default()
            .push(QualifiedRecoveryModules {
                module_path: module_path.clone(),
                modules: modules.clone(),
            });
    }
    recovered
}

fn normalized_qualified_path(path: &str) -> String {
    let mut normalized = String::with_capacity(path.len());
    for (index, segment) in path.split("::").enumerate() {
        if index > 0 {
            normalized.push_str("::");
        }
        if let Some(first) = segment.as_bytes().first().copied() {
            if first.is_ascii() {
                normalized.push((first as char).to_ascii_lowercase());
                normalized.push_str(&segment[1..]);
            } else {
                normalized.push_str(segment);
            }
        }
    }
    normalized
}

impl AdtRegistry {
    fn imported_descriptor_candidates(&self) -> ImportedDescriptorCandidates {
        let mut candidates = ImportedDescriptorCandidateIndexes::default();
        let mut targets_by_type = HashMap::<String, HashSet<_>>::new();
        let mut targets_by_type_arity = HashMap::<(String, usize), HashSet<_>>::new();
        for (index, descriptor) in self.descriptors.iter().enumerate() {
            let Some(module_name) = descriptor.module_name.as_ref() else {
                continue;
            };
            if descriptor.visibility != Visibility::Public {
                continue;
            }
            record_imported_descriptor_index_construction(1);
            crate::adt::lookup_validation::record_import_path_comparison();
            let target = (descriptor.package_name.clone(), module_name.clone());
            record_imported_descriptor_index_construction(2);
            targets_by_type
                .entry(descriptor.type_name.clone())
                .or_default()
                .insert(target.clone());
            targets_by_type_arity
                .entry((
                    descriptor.type_name.clone(),
                    descriptor.type_parameters.len(),
                ))
                .or_default()
                .insert(target.clone());
            self.record_imported_descriptor_candidates(index, descriptor, &target, &mut candidates);
        }
        ImportedDescriptorCandidates {
            any_arity: candidates.any_arity,
            exact_arity: candidates.exact_arity,
            consistent_any_arity: finish_consistent_imported_candidates(
                candidates.consistent_any_arity,
            ),
            consistent_exact_arity: finish_consistent_imported_candidates(
                candidates.consistent_exact_arity,
            ),
            targets_by_type,
            targets_by_type_arity,
        }
    }

    fn record_imported_descriptor_candidates(
        &self,
        index: usize,
        descriptor: &AdtDescriptor,
        target: &(Option<String>, String),
        candidates: &mut ImportedDescriptorCandidateIndexes,
    ) {
        let terminal_identity = self
            .terminal_descriptor_for_alias(descriptor)
            .unwrap_or_else(|| self.canonical_descriptor_for(descriptor))
            .identity();
        crate::adt::lookup_validation::record_import_path_comparison();
        record_imported_descriptor_index_construction(4);
        let any_arity_key = (
            target.0.clone(),
            target.1.clone(),
            descriptor.type_name.clone(),
        );
        let exact_arity_key = (
            target.0.clone(),
            target.1.clone(),
            descriptor.type_name.clone(),
            descriptor.type_parameters.len(),
        );
        record_imported_candidate(&mut candidates.any_arity, any_arity_key.clone(), index);
        record_imported_candidate(&mut candidates.exact_arity, exact_arity_key.clone(), index);
        record_consistent_imported_candidate(
            &mut candidates.consistent_any_arity,
            any_arity_key,
            index,
            terminal_identity.clone(),
            &self.descriptors,
        );
        record_consistent_imported_candidate(
            &mut candidates.consistent_exact_arity,
            exact_arity_key,
            index,
            terminal_identity,
            &self.descriptors,
        );
    }
}

fn bare_import_targets_by_owner(
    uses: &[UseDecl],
) -> HashMap<ResolvedImportOwner, HashSet<(Option<String>, String)>> {
    let mut targets = HashMap::new();
    for use_decl in uses {
        if !crate::name_recovery::use_decl_contributes_bare_exports(use_decl) {
            continue;
        }
        record_imported_descriptor_index_construction(1);
        crate::adt::lookup_validation::record_import_path_comparison();
        let target = use_decl.resolved_target();
        targets
            .entry(use_decl.resolved_owner())
            .or_insert_with(HashSet::new)
            .insert((target.package, target.module));
    }
    targets
}

impl AdtRegistry {
    fn imported_descriptor_retained_entries(&self) -> usize {
        self.bare_import_targets_by_owner
            .values()
            .map(HashSet::len)
            .sum::<usize>()
            + self.imported_descriptors_by_type.len()
            + self.imported_descriptors_by_type_arity.len()
            + self.consistent_imported_descriptors_by_type.len()
            + self.consistent_imported_descriptors_by_type_arity.len()
            + self
                .imported_descriptor_targets_by_type
                .values()
                .map(HashSet::len)
                .sum::<usize>()
            + self
                .imported_descriptor_targets_by_type_arity
                .values()
                .map(HashSet::len)
                .sum::<usize>()
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ImportedDescriptorIndexWork {
    pub(crate) construction_work: usize,
    pub(crate) retained_entries: usize,
}

#[cfg(test)]
thread_local! {
    static IMPORTED_DESCRIPTOR_INDEX_WORK: std::cell::Cell<ImportedDescriptorIndexWork> =
        const { std::cell::Cell::new(ImportedDescriptorIndexWork { construction_work: 0, retained_entries: 0 }) };
}

#[cfg(test)]
fn record_imported_descriptor_index_construction(units: usize) {
    IMPORTED_DESCRIPTOR_INDEX_WORK.set(ImportedDescriptorIndexWork {
        construction_work: IMPORTED_DESCRIPTOR_INDEX_WORK.get().construction_work + units,
        retained_entries: IMPORTED_DESCRIPTOR_INDEX_WORK.get().retained_entries,
    });
}

#[cfg(not(test))]
fn record_imported_descriptor_index_construction(_units: usize) {}

#[cfg(test)]
fn record_imported_descriptor_index_retained(entries: usize) {
    IMPORTED_DESCRIPTOR_INDEX_WORK.set(ImportedDescriptorIndexWork {
        construction_work: IMPORTED_DESCRIPTOR_INDEX_WORK.get().construction_work,
        retained_entries: entries,
    });
}

#[cfg(not(test))]
fn record_imported_descriptor_index_retained(_entries: usize) {}

#[cfg(test)]
pub(crate) fn reset_imported_descriptor_index_work() {
    IMPORTED_DESCRIPTOR_INDEX_WORK.set(ImportedDescriptorIndexWork::default());
}

#[cfg(test)]
pub(crate) fn imported_descriptor_index_work() -> ImportedDescriptorIndexWork {
    IMPORTED_DESCRIPTOR_INDEX_WORK.get()
}

fn record_consistent_imported_candidate<K: std::hash::Hash + Eq>(
    candidates: &mut HashMap<K, ConsistentImportedDescriptorCandidate>,
    key: K,
    index: usize,
    terminal_identity: String,
    descriptors: &[AdtDescriptor],
) {
    crate::adt::lookup_validation::record_import_path_comparison();
    match candidates.entry(key) {
        std::collections::hash_map::Entry::Vacant(entry) => {
            entry.insert(ConsistentImportedDescriptorCandidate {
                terminal_identity: Some(terminal_identity),
                representative: index,
            });
        }
        std::collections::hash_map::Entry::Occupied(mut entry) => {
            let candidate = entry.get_mut();
            if candidate.terminal_identity.as_deref() != Some(terminal_identity.as_str()) {
                candidate.terminal_identity = None;
            } else if descriptor_stable_source_key(&descriptors[index])
                < descriptor_stable_source_key(&descriptors[candidate.representative])
            {
                candidate.representative = index;
            }
        }
    }
}

fn finish_consistent_imported_candidates<K: std::hash::Hash + Eq>(
    candidates: HashMap<K, ConsistentImportedDescriptorCandidate>,
) -> HashMap<K, Option<usize>> {
    candidates
        .into_iter()
        .map(|(key, candidate)| {
            (
                key,
                candidate
                    .terminal_identity
                    .is_some()
                    .then_some(candidate.representative),
            )
        })
        .collect()
}

fn descriptor_stable_source_key(descriptor: &AdtDescriptor) -> (Option<&str>, Option<&str>, &str) {
    (
        descriptor.package_name.as_deref(),
        descriptor.module_name.as_deref(),
        descriptor.type_name.as_str(),
    )
}

fn record_imported_candidate<K: std::hash::Hash + Eq>(
    candidates: &mut HashMap<K, Option<usize>>,
    key: K,
    index: usize,
) {
    crate::adt::lookup_validation::record_import_path_comparison();
    match candidates.entry(key) {
        std::collections::hash_map::Entry::Vacant(entry) => {
            entry.insert(Some(index));
        }
        std::collections::hash_map::Entry::Occupied(mut entry) => {
            entry.insert(None);
        }
    }
}

#[cfg(test)]
mod tests;
