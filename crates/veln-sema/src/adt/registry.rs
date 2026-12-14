use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use veln_ast::{PublicAlias, ResolvedImportOwner, UseDecl, Visibility};
use veln_core::CoreType;
use veln_source::{SourcePath, SourceSpan};

use crate::semantic_model::Type;

use super::descriptors::{
    AdtConstructor, AdtDescriptor, AdtVariantDescriptor, ParameterVarianceLookup, Variance,
};
use super::lookup_validation::{constructor_matches_visible_path, same_descriptor};

type ImportedDescriptorTarget = (Option<String>, String);
type ImportedDescriptorTargetsByTypeArity =
    HashMap<(String, usize), HashSet<ImportedDescriptorTarget>>;
type ImportedDescriptorLookupKey = (ResolvedImportOwner, String, Option<usize>);
type ImportedDescriptorLookupCache =
    Arc<std::sync::Mutex<HashMap<ImportedDescriptorLookupKey, Option<usize>>>>;

mod aliases;
mod build;
#[cfg(test)]
pub(crate) use build::{
    ImportedDescriptorIndexWork, imported_descriptor_index_work,
    reset_imported_descriptor_index_work,
};
mod constructors;
mod import_owners;
use import_owners::ImportOwners;
mod lookup_helpers;
mod visibility;

#[derive(Clone, Debug)]
pub(crate) struct AdtDeclarationFacts {
    // Inherited scope rebuilding also normalizes alias and variance metadata.
    // Mutations clear this until the full declaration pipeline finishes again.
    extension_ready: bool,
    descriptors: Vec<AdtDescriptor>,
    variant_declaration_orders: Vec<Arc<VariantDeclarationOrder>>,
    descriptors_by_type_name: HashMap<String, Vec<usize>>,
    descriptors_by_source_identity: HashMap<(Option<String>, Option<String>, String), Vec<usize>>,
    descriptors_by_identity: HashMap<String, Vec<usize>>,
    imported_descriptors_by_type: HashMap<(Option<String>, String, String), Option<usize>>,
    imported_descriptors_by_type_arity:
        HashMap<(Option<String>, String, String, usize), Option<usize>>,
    consistent_imported_descriptors_by_type:
        HashMap<(Option<String>, String, String), Option<usize>>,
    consistent_imported_descriptors_by_type_arity:
        HashMap<(Option<String>, String, String, usize), Option<usize>>,
    imported_descriptor_targets_by_type: HashMap<String, HashSet<(Option<String>, String)>>,
    imported_descriptor_targets_by_type_arity: ImportedDescriptorTargetsByTypeArity,
    parameter_variances_by_identity: HashMap<String, HashMap<usize, Option<Vec<Variance>>>>,
    variants_by_name: HashMap<String, Vec<(usize, usize)>>,
    variants_by_descriptor: HashMap<DescriptorKey, HashMap<String, Option<usize>>>,
    annotation_types: BTreeMap<(Option<String>, Option<String>, String), Type>,
    type_alias_identities: BTreeSet<DescriptorKey>,
    type_alias_exposure_segments: Vec<Arc<[TypeAliasExposureNode]>>,
    type_alias_exposure_paths: BTreeMap<DescriptorKey, TypeAliasExposurePathRecord>,
    resolved_type_alias_declarations: BTreeSet<TypeAliasDeclarationIdentity>,
    declaration_spans: HashMap<DescriptorKey, SourceSpan>,
    variant_declaration_spans: HashMap<VariantDescriptorKey, SourceSpan>,
    quarantined_type_identities: HashSet<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct AdtRegistry {
    declarations: Arc<AdtDeclarationFacts>,
    companion_access_targets: BTreeMap<String, String>,
    qualified_import_modules: HashMap<(ResolvedImportOwner, String), QualifiedImportModules>,
    qualified_import_recovery_modules:
        HashMap<(ResolvedImportOwner, String), Vec<QualifiedRecoveryModules>>,
    bare_import_targets_by_owner: HashMap<ResolvedImportOwner, HashSet<(Option<String>, String)>>,
    unique_imported_descriptor_cache: ImportedDescriptorLookupCache,
    consistent_imported_descriptor_cache: ImportedDescriptorLookupCache,
    source_import_indexes_ready: bool,
    source_import_count: usize,
    import_owner_scope: Arc<[UseDecl]>,
    import_owners: Arc<ImportOwners>,
    local_descriptor_start: usize,
}

impl std::ops::Deref for AdtRegistry {
    type Target = AdtDeclarationFacts;

    fn deref(&self) -> &Self::Target {
        &self.declarations
    }
}

impl AdtRegistry {
    fn declarations_mut(&mut self) -> &mut AdtDeclarationFacts {
        let declarations = Arc::make_mut(&mut self.declarations);
        declarations.extension_ready = false;
        declarations
    }

    fn mark_declarations_reusable(&mut self) {
        Arc::make_mut(&mut self.declarations).extension_ready = true;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum QualifiedSourceIdentity {
    Source((Option<String>, Option<String>, String)),
    Ambiguous,
    CompilerKnown(String),
}

#[derive(Clone, Debug, Default)]
struct QualifiedImportModules {
    exact: BTreeSet<(Option<String>, String)>,
    implicit: BTreeSet<(Option<String>, String)>,
}

#[derive(Clone, Debug)]
struct QualifiedRecoveryModules {
    module_path: String,
    modules: QualifiedImportModules,
}

#[derive(Debug, Default)]
struct ImportedDescriptorCandidates {
    any_arity: HashMap<(Option<String>, String, String), Option<usize>>,
    exact_arity: HashMap<(Option<String>, String, String, usize), Option<usize>>,
    consistent_any_arity: HashMap<(Option<String>, String, String), Option<usize>>,
    consistent_exact_arity: HashMap<(Option<String>, String, String, usize), Option<usize>>,
    targets_by_type: HashMap<String, HashSet<(Option<String>, String)>>,
    targets_by_type_arity: ImportedDescriptorTargetsByTypeArity,
}

#[derive(Debug, Default)]
struct ImportedDescriptorCandidateIndexes {
    any_arity: HashMap<(Option<String>, String, String), Option<usize>>,
    exact_arity: HashMap<(Option<String>, String, String, usize), Option<usize>>,
    consistent_any_arity:
        HashMap<(Option<String>, String, String), ConsistentImportedDescriptorCandidate>,
    consistent_exact_arity:
        HashMap<(Option<String>, String, String, usize), ConsistentImportedDescriptorCandidate>,
}

#[derive(Debug)]
struct ConsistentImportedDescriptorCandidate {
    terminal_identity: Option<String>,
    representative: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TypeAliasDeclarationIdentity {
    package_name: Option<String>,
    module_name: Option<String>,
    file: SourcePath,
    start: usize,
    end: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct TypeAliasExposureDeclaration {
    pub(crate) identity: String,
    pub(crate) span: SourceSpan,
}

#[derive(Clone, Debug)]
struct TypeAliasExposureNode {
    declaration: TypeAliasExposureDeclaration,
    inherited: Option<TypeAliasExposureNodeId>,
}

#[derive(Clone, Copy, Debug)]
struct TypeAliasExposureNodeId {
    segment: usize,
    offset: usize,
}

#[derive(Clone, Debug)]
struct TypeAliasExposurePathRecord {
    outer_node: TypeAliasExposureNodeId,
    terminal: Arc<AdtDescriptor>,
}

#[derive(Clone, Copy)]
pub(crate) struct TypeAliasExposurePath<'a> {
    segments: &'a [Arc<[TypeAliasExposureNode]>],
    record: &'a TypeAliasExposurePathRecord,
}

impl TypeAliasExposurePath<'_> {
    pub(crate) fn outer_identity(&self) -> &str {
        &self.node(self.record.outer_node).declaration.identity
    }

    pub(crate) fn declarations(&self) -> TypeAliasExposureDeclarations<'_> {
        TypeAliasExposureDeclarations {
            segments: self.segments,
            next: Some(self.record.outer_node),
        }
    }

    fn node(&self, id: TypeAliasExposureNodeId) -> &TypeAliasExposureNode {
        &self.segments[id.segment][id.offset]
    }
}

pub(crate) struct TypeAliasExposureDeclarations<'a> {
    segments: &'a [Arc<[TypeAliasExposureNode]>],
    next: Option<TypeAliasExposureNodeId>,
}

impl<'a> Iterator for TypeAliasExposureDeclarations<'a> {
    type Item = &'a TypeAliasExposureDeclaration;

    fn next(&mut self) -> Option<Self::Item> {
        let id = self.next?;
        let node = &self.segments[id.segment][id.offset];
        self.next = node.inherited;
        Some(&node.declaration)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct DescriptorKey {
    package_name: Option<String>,
    module_name: Option<String>,
    type_name: String,
    nominal_identity: Option<String>,
    arity: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct VariantDescriptorKey {
    descriptor: DescriptorKey,
    variant_name: String,
}

impl DescriptorKey {
    pub(super) fn new(descriptor: &AdtDescriptor) -> Self {
        Self {
            package_name: descriptor.package_name.clone(),
            module_name: descriptor.module_name.clone(),
            type_name: descriptor.type_name.clone(),
            nominal_identity: descriptor.nominal_identity.clone(),
            arity: descriptor.type_parameters.len(),
        }
    }
}

impl VariantDescriptorKey {
    fn new(descriptor: &AdtDescriptor, variant: &AdtVariantDescriptor) -> Self {
        Self {
            descriptor: DescriptorKey::new(descriptor),
            variant_name: variant.name.clone(),
        }
    }
}

impl TypeAliasDeclarationIdentity {
    fn new(alias: &PublicAlias) -> Self {
        let span = alias.span.resolved_or_generated();
        Self {
            package_name: alias.package_name.clone(),
            module_name: alias.module_name.clone(),
            file: span.file,
            start: span.start.offset,
            end: span.end.offset,
        }
    }
}

#[derive(Debug)]
pub(crate) struct VariantDeclarationOrder {
    names: Vec<String>,
    coverage_cases: Vec<String>,
    ranks: HashMap<String, usize>,
}

impl VariantDeclarationOrder {
    pub(crate) fn len(&self) -> usize {
        self.names.len()
    }

    pub(crate) fn rank(&self, name: &str) -> Option<usize> {
        self.ranks.get(name).copied()
    }

    pub(crate) fn name(&self, rank: usize) -> Option<&str> {
        self.names.get(rank).map(String::as_str)
    }

    pub(crate) fn coverage_case(&self, rank: usize) -> Option<&str> {
        self.coverage_cases.get(rank).map(String::as_str)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConstructorLookup<'a> {
    Found(AdtConstructor<'a>),
    Ambiguous,
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VariantLookup<'a> {
    Found(&'a AdtVariantDescriptor),
    Ambiguous,
    Missing,
}

#[derive(Clone, Copy)]
pub(crate) enum ConstructorShape {
    Nullary,
    Payload,
}

impl ConstructorShape {
    fn matches(self, constructor: AdtConstructor<'_>) -> bool {
        match self {
            Self::Nullary => constructor.variant.payload_fields.is_empty(),
            Self::Payload => !constructor.variant.payload_fields.is_empty(),
        }
    }
}

impl AdtRegistry {
    pub(crate) fn quarantine_public_source_types(
        &mut self,
        invalid: &HashSet<(Option<String>, Option<String>, String)>,
    ) {
        let invalid_identities = self
            .descriptors
            .iter()
            .filter(|descriptor| {
                invalid.contains(&(
                    descriptor.package_name.clone(),
                    descriptor.module_name.clone(),
                    descriptor.type_name.clone(),
                ))
            })
            .map(AdtDescriptor::identity)
            .collect::<HashSet<_>>();
        let invalid_aliases = self
            .type_alias_exposure_paths
            .iter()
            .filter(|(_, path)| invalid_identities.contains(&path.terminal.identity()))
            .map(|(key, _)| key.clone())
            .collect::<HashSet<_>>();
        for descriptor in &mut self.declarations_mut().descriptors {
            if invalid_identities.contains(&descriptor.identity())
                || invalid_aliases.contains(&DescriptorKey::new(descriptor))
            {
                descriptor.visibility = Visibility::Private;
            }
        }
        self.declarations_mut()
            .quarantined_type_identities
            .extend(invalid_identities);
        if self.source_import_indexes_ready {
            self.rebuild_shared_imported_descriptor_indexes();
            self.rebuild_imported_descriptor_indexes();
        }
    }

    pub(crate) fn descriptor_is_quarantined(&self, descriptor: &AdtDescriptor) -> bool {
        if !self.has_quarantined_types() {
            return false;
        }
        let terminal = self
            .terminal_descriptor_for_alias(descriptor)
            .unwrap_or_else(|| self.canonical_descriptor_for(descriptor));
        self.quarantined_type_identities
            .contains(&terminal.identity())
    }

    pub(crate) fn has_quarantined_types(&self) -> bool {
        !self.quarantined_type_identities.is_empty()
    }

    pub(crate) fn quarantined_type_identities(&self) -> impl Iterator<Item = &String> {
        self.quarantined_type_identities.iter()
    }

    pub(crate) fn quarantine_source_variant_payload_types(
        &mut self,
        invalid: &HashSet<(Option<String>, Option<String>, String, String)>,
    ) -> usize {
        let mut work = 0;
        let mut invalid_identities = HashMap::<String, HashSet<String>>::new();
        for descriptor in &self.descriptors {
            work += 1;
            for variant in &descriptor.variants {
                work += 1;
                if invalid.contains(&(
                    descriptor.package_name.clone(),
                    descriptor.module_name.clone(),
                    descriptor.type_name.clone(),
                    variant.name.clone(),
                )) {
                    invalid_identities
                        .entry(descriptor.identity())
                        .or_default()
                        .insert(variant.name.clone());
                }
            }
        }
        for descriptor in &mut self.declarations_mut().descriptors {
            work += 1;
            let identity = descriptor.identity();
            for variant in &mut descriptor.variants {
                work += 1;
                if !invalid_identities
                    .get(&identity)
                    .is_some_and(|variants| variants.contains(&variant.name))
                {
                    continue;
                }
                for field in &mut variant.payload_fields {
                    field.ty = super::descriptors::AdtPayloadType::Concrete(Type::Unknown);
                }
            }
        }
        work
    }

    pub(crate) fn resolves_type_alias(&self, alias: &PublicAlias) -> bool {
        self.resolved_type_alias_declarations
            .contains(&TypeAliasDeclarationIdentity::new(alias))
    }

    fn descriptors_named(&self, name: &str) -> impl DoubleEndedIterator<Item = &AdtDescriptor> {
        self.descriptors_by_type_name
            .get(name)
            .into_iter()
            .flatten()
            .map(|index| self.descriptor_lookup_candidate(*index))
    }

    fn descriptor_lookup_candidate(&self, index: usize) -> &AdtDescriptor {
        #[cfg(test)]
        descriptor_lookup_counters::record_candidate_scan();
        &self.descriptors[index]
    }

    fn variants_named(
        &self,
        name: &str,
    ) -> impl Iterator<Item = (&AdtDescriptor, &AdtVariantDescriptor)> {
        self.variants_by_name.get(name).into_iter().flatten().map(
            |(descriptor_index, variant_index)| {
                let descriptor = &self.descriptors[*descriptor_index];
                (descriptor, &descriptor.variants[*variant_index])
            },
        )
    }

    pub(crate) fn descriptor_for_type(&self, ty: &Type) -> Option<&AdtDescriptor> {
        let (identity, args) = match ty {
            Type::Named { identity, args, .. } | Type::VariantRefinement { identity, args, .. } => {
                (identity, args)
            }
            _ => return None,
        };
        self.descriptors_by_identity
            .get(identity.as_ref())
            .into_iter()
            .flatten()
            .map(|index| {
                #[cfg(test)]
                descriptor_lookup_counters::record_candidate_scan();
                &self.descriptors[*index]
            })
            .find(|descriptor| descriptor.type_parameters.len() == args.len())
    }

    pub(crate) fn parameter_variances_for_identity(
        &self,
        identity: &str,
        arity: usize,
    ) -> Option<&[Variance]> {
        #[cfg(test)]
        parameter_variance_lookup_counters::record_index_lookup();
        self.parameter_variances_by_identity
            .get(identity)
            .and_then(|by_arity| by_arity.get(&arity))
            .and_then(Option::as_deref)
    }

    #[cfg(test)]
    pub(crate) fn clear_parameter_variances_for_identity(&mut self, identity: &str) {
        for descriptor in &mut self.declarations_mut().descriptors {
            if descriptor.identity() == identity && descriptor.nominal_identity.is_none() {
                descriptor.parameter_variances.clear();
            }
        }
        self.rebuild_parameter_variance_index();
    }

    pub(crate) fn declaration_span_for_type(&self, ty: &Type) -> Option<&SourceSpan> {
        let descriptor = self.descriptor_for_type(ty)?;
        self.declaration_spans.get(&DescriptorKey::new(descriptor))
    }

    pub(crate) fn declaration_span(&self, descriptor: &AdtDescriptor) -> Option<&SourceSpan> {
        self.declaration_spans.get(&DescriptorKey::new(descriptor))
    }

    pub(crate) fn variant_for_descriptor<'a>(
        &'a self,
        descriptor: &'a AdtDescriptor,
        name: &str,
    ) -> VariantLookup<'a> {
        #[cfg(test)]
        variant_lookup_counters::record_index_lookup();
        let Some(variant_index) = self
            .variants_by_descriptor
            .get(&DescriptorKey::new(descriptor))
            .and_then(|variants| variants.get(name))
        else {
            return VariantLookup::Missing;
        };
        let Some(variant_index) = variant_index else {
            return VariantLookup::Ambiguous;
        };
        descriptor
            .variants
            .get(*variant_index)
            .map_or(VariantLookup::Missing, VariantLookup::Found)
    }

    pub(crate) fn variant_declaration_span(
        &self,
        descriptor: &AdtDescriptor,
        variant: &AdtVariantDescriptor,
    ) -> Option<&SourceSpan> {
        self.variant_declaration_spans
            .get(&VariantDescriptorKey::new(descriptor, variant))
    }

    pub(crate) fn variant_declaration_order_for_type(
        &self,
        ty: &Type,
    ) -> Option<Arc<VariantDeclarationOrder>> {
        let (identity, args) = match ty {
            Type::Named { identity, args, .. } | Type::VariantRefinement { identity, args, .. } => {
                (identity, args)
            }
            _ => return None,
        };
        self.descriptors_by_identity
            .get(identity.as_ref())
            .into_iter()
            .flatten()
            .copied()
            .find(|index| self.descriptors[*index].type_parameters.len() == args.len())
            .map(|index| Arc::clone(&self.variant_declaration_orders[index]))
    }

    pub(crate) fn variant_declaration_order_for_descriptor(
        &self,
        descriptor: &AdtDescriptor,
    ) -> Option<Arc<VariantDeclarationOrder>> {
        self.descriptors_by_identity
            .get(&descriptor.identity())
            .into_iter()
            .flatten()
            .copied()
            .find(|index| {
                self.descriptors[*index].type_parameters.len() == descriptor.type_parameters.len()
            })
            .map(|index| Arc::clone(&self.variant_declaration_orders[index]))
    }

    pub(crate) fn descriptor_for_type_in_module(
        &self,
        ty: &Type,
        module_name: Option<&str>,
    ) -> Option<&AdtDescriptor> {
        let (name, identity, args) = match ty {
            Type::Named {
                name,
                identity,
                args,
            }
            | Type::VariantRefinement {
                name,
                identity,
                args,
                ..
            } => (name, identity, args),
            _ => return None,
        };
        if identity != name
            && let Some(descriptor) = self
                .descriptors_by_identity
                .get(identity.as_ref())
                .into_iter()
                .flatten()
                .rev()
                .map(|index| self.descriptor_lookup_candidate(*index))
                .find(|descriptor| descriptor.type_parameters.len() == args.len())
        {
            return Some(descriptor);
        }
        if name.contains("::") {
            return None;
        }
        let indices = self
            .descriptors_by_source_identity
            .iter()
            .filter(|((_, candidate_module, candidate_name), _)| {
                candidate_module.as_deref() == module_name && candidate_name == name
            })
            .flat_map(|(_, indices)| indices)
            .copied()
            .collect::<Vec<_>>();
        indices
            .into_iter()
            .rev()
            .map(|index| self.descriptor_lookup_candidate(index))
            .find(|descriptor| descriptor.type_parameters.len() == args.len())
    }

    pub(crate) fn unique_public_descriptor_for_type_in_module(
        &self,
        name: &str,
        args_len: usize,
        package_name: Option<&str>,
        module_name: &str,
    ) -> Option<&AdtDescriptor> {
        let mut descriptors = self
            .descriptors_by_source_identity
            .get(&(
                package_name.map(str::to_string),
                Some(module_name.to_string()),
                name.to_string(),
            ))
            .into_iter()
            .flatten()
            .rev()
            .map(|index| self.descriptor_lookup_candidate(*index))
            .filter(|descriptor| {
                descriptor.type_parameters.len() == args_len
                    && descriptor.visibility == Visibility::Public
            });
        let descriptor = descriptors.next()?;
        descriptors.next().is_none().then_some(descriptor)
    }

    pub(crate) fn descriptor_for_type_prefer_module(
        &self,
        ty: &Type,
        module_name: Option<&str>,
    ) -> Option<&AdtDescriptor> {
        self.descriptor_for_type_in_module(ty, module_name)
            .or_else(|| self.descriptor_for_type(ty))
    }

    pub(crate) fn descriptor_for_type_path(
        &self,
        name: &str,
        args_len: usize,
        current_module: Option<&str>,
        uses: &[UseDecl],
    ) -> Option<&AdtDescriptor> {
        self.descriptor_for_type_path_with_arity(name, Some(args_len), current_module, uses)
    }

    pub(crate) fn unique_descriptor_for_type_path(
        &self,
        name: &str,
        args_len: usize,
        current_module: Option<&str>,
        uses: &[UseDecl],
    ) -> Option<&AdtDescriptor> {
        if name.contains("::") {
            let segments = name.split("::").map(str::to_string).collect::<Vec<_>>();
            let type_name = segments.last()?;
            let identity =
                self.qualified_source_identity(type_name, &segments, current_module, uses);
            return self.unique_qualified_descriptor_for_identity(
                &identity,
                Some(args_len),
                &segments,
                current_module,
                uses,
            );
        }
        self.unique_unqualified_descriptor_for_type_path(name, args_len, current_module, uses)
    }

    fn unique_unqualified_descriptor_for_type_path(
        &self,
        name: &str,
        args_len: usize,
        current_module: Option<&str>,
        uses: &[UseDecl],
    ) -> Option<&AdtDescriptor> {
        let descriptor = self.descriptor_for_type_path(name, args_len, current_module, uses)?;
        let indices = self.descriptors_by_source_identity.get(&(
            descriptor.package_name.clone(),
            descriptor.module_name.clone(),
            descriptor.type_name.clone(),
        ))?;
        let selected_index = indices
            .iter()
            .copied()
            .find(|index| std::ptr::eq(self.descriptor_lookup_candidate(*index), descriptor))?;
        let selected_is_local = selected_index >= self.local_descriptor_start;
        let mut matches = indices.iter().copied().filter_map(|index| {
            let candidate = self.descriptor_lookup_candidate(index);
            ((index >= self.local_descriptor_start) == selected_is_local
                && candidate.type_name == descriptor.type_name
                && candidate.module_name == descriptor.module_name
                && candidate.type_parameters.len() == args_len)
                .then_some(candidate)
        });
        let unique = matches.next()?;
        matches.next().is_none().then_some(unique)
    }

    pub(crate) fn type_alias_exposure_path(
        &self,
        descriptor: &AdtDescriptor,
    ) -> Option<TypeAliasExposurePath<'_>> {
        self.type_alias_exposure_paths
            .get(&DescriptorKey::new(descriptor))
            .map(|record| TypeAliasExposurePath {
                segments: &self.type_alias_exposure_segments,
                record,
            })
    }

    pub(crate) fn terminal_descriptor_for_alias(
        &self,
        descriptor: &AdtDescriptor,
    ) -> Option<&AdtDescriptor> {
        self.type_alias_exposure_paths
            .get(&DescriptorKey::new(descriptor))
            .map(|path| path.terminal.as_ref())
    }

    fn type_alias_terminal_keys(&self) -> impl Iterator<Item = DescriptorKey> + '_ {
        self.type_alias_exposure_paths
            .values()
            .map(|path| DescriptorKey::new(&path.terminal))
    }

    pub(crate) fn descriptor_for_type_path_any_arity(
        &self,
        name: &str,
        current_module: Option<&str>,
        uses: &[UseDecl],
    ) -> Option<&AdtDescriptor> {
        self.descriptor_for_type_path_with_arity(name, None, current_module, uses)
    }
}

impl ParameterVarianceLookup for AdtRegistry {
    fn parameter_variances_for_identity(
        &self,
        identity: &str,
        arity: usize,
    ) -> Option<&[Variance]> {
        AdtRegistry::parameter_variances_for_identity(self, identity, arity)
    }

    fn known_distinct_type_identities(&self, left: &str, right: &str) -> bool {
        // Non-prelude aliases already carry their target's nominal identity.
        // A prelude exposure has its own ID, but its registered terminal still
        // identifies the same declared type.
        let terminal = |identity: &str| {
            let descriptor = self
                .descriptors_by_identity
                .get(identity)?
                .iter()
                .map(|index| &self.descriptors[*index])
                .find(|descriptor| descriptor.nominal_identity.is_none())?;
            Some(
                self.terminal_descriptor_for_alias(descriptor)
                    .unwrap_or(descriptor),
            )
        };
        match (terminal(left), terminal(right)) {
            (Some(left), Some(right)) => descriptor_identity(left) != descriptor_identity(right),
            _ => false,
        }
    }
}

#[cfg(test)]
pub(crate) mod parameter_variance_lookup_counters {
    use std::cell::Cell;

    thread_local! {
        static BUILD_CANDIDATE_SCANS: Cell<usize> = const { Cell::new(0) };
        static INDEX_LOOKUPS: Cell<usize> = const { Cell::new(0) };
    }

    pub(crate) fn reset() {
        BUILD_CANDIDATE_SCANS.set(0);
        INDEX_LOOKUPS.set(0);
    }

    pub(super) fn record_build_candidate_scan() {
        BUILD_CANDIDATE_SCANS.set(BUILD_CANDIDATE_SCANS.get() + 1);
    }

    pub(crate) fn build_candidate_scans() -> usize {
        BUILD_CANDIDATE_SCANS.get()
    }

    pub(super) fn record_index_lookup() {
        INDEX_LOOKUPS.set(INDEX_LOOKUPS.get() + 1);
    }

    pub(crate) fn index_lookups() -> usize {
        INDEX_LOOKUPS.get()
    }
}

mod qualified_lookup;

#[cfg(test)]
pub(in crate::adt) mod type_alias_resolution_counters {
    use std::cell::Cell;

    thread_local! {
        static WORK: Cell<usize> = const { Cell::new(0) };
        static PROVENANCE_NODES: Cell<usize> = const { Cell::new(0) };
    }

    pub(in crate::adt) fn reset() {
        WORK.set(0);
        PROVENANCE_NODES.set(0);
    }

    pub(super) fn record_work() {
        WORK.set(WORK.get() + 1);
    }

    pub(in crate::adt) fn work() -> usize {
        WORK.get()
    }

    pub(super) fn record_provenance_node() {
        PROVENANCE_NODES.set(PROVENANCE_NODES.get() + 1);
    }

    pub(in crate::adt) fn provenance_nodes() -> usize {
        PROVENANCE_NODES.get()
    }
}

fn descriptor_identity(descriptor: &AdtDescriptor) -> (Option<String>, Option<String>, String) {
    (
        descriptor.package_name.clone(),
        descriptor.module_name.clone(),
        descriptor.type_name.clone(),
    )
}

#[cfg(test)]
pub(super) mod constructor_lookup_counters {
    use std::cell::Cell;

    thread_local! {
        static CANDIDATE_SCANS: Cell<usize> = const { Cell::new(0) };
    }

    pub(in crate::adt) fn reset() {
        CANDIDATE_SCANS.set(0);
    }

    pub(super) fn record_candidate_scan() {
        CANDIDATE_SCANS.set(CANDIDATE_SCANS.get() + 1);
    }

    pub(in crate::adt) fn candidate_scans() -> usize {
        CANDIDATE_SCANS.get()
    }
}

#[cfg(test)]
pub(crate) mod descriptor_lookup_counters {
    use std::cell::Cell;

    thread_local! {
        static CANDIDATE_SCANS: Cell<usize> = const { Cell::new(0) };
    }

    pub(crate) fn reset() {
        CANDIDATE_SCANS.set(0);
    }

    pub(super) fn record_candidate_scan() {
        CANDIDATE_SCANS.set(CANDIDATE_SCANS.get() + 1);
    }

    pub(crate) fn candidate_scans() -> usize {
        CANDIDATE_SCANS.get()
    }
}

#[cfg(test)]
pub(crate) mod variant_lookup_counters {
    use std::cell::Cell;

    thread_local! {
        static INDEX_LOOKUPS: Cell<usize> = const { Cell::new(0) };
    }

    pub(crate) fn reset() {
        INDEX_LOOKUPS.set(0);
    }

    pub(super) fn record_index_lookup() {
        INDEX_LOOKUPS.set(INDEX_LOOKUPS.get() + 1);
    }

    pub(crate) fn index_lookups() -> usize {
        INDEX_LOOKUPS.get()
    }
}
