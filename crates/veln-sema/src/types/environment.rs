use super::*;
use veln_ast::NameOccurrence;

use crate::adt::registry::AdtRegistry;

type FunctionPublicationKey = (
    Option<String>,
    Option<String>,
    String,
    SourcePath,
    usize,
    usize,
);

type BareModuleValueKey = (Option<String>, Option<String>, String);
type ModuleValueOwner = (Option<String>, Option<String>);

type ModuleValueTarget = (Option<String>, Option<String>);
type ModuleValueImportKey = (ModuleValueOwner, ModuleValueTarget);
type QualifiedModuleValueKey = (veln_ast::ResolvedImportOwner, String);
struct ResolutionUseIndex {
    by_owner: HashMap<ResolvedImportOwner, Arc<[UseDecl]>>,
    empty: Arc<[UseDecl]>,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ResolutionUseWork {
    pub(crate) scanned_imports: usize,
    pub(crate) owner_lookups: usize,
}

#[cfg(test)]
thread_local! {
    static RESOLUTION_USE_WORK: std::cell::Cell<ResolutionUseWork> = const {
        std::cell::Cell::new(ResolutionUseWork { scanned_imports: 0, owner_lookups: 0 })
    };
}

type NamedTypeSymbolKey = (Option<String>, Option<String>, String);

#[derive(Clone, Copy, Debug, Default)]
struct NamedTypeSymbolVisibility {
    present: bool,
    public: bool,
}

#[derive(Clone, Debug)]
enum QualifiedModuleValueImportSelection {
    Unique(Box<UseDecl>),
    Ambiguous(Vec<UseDecl>),
}

#[derive(Debug)]
struct BareModuleValueExposure {
    candidates: BTreeSet<ModuleValueIdentity>,
    active: BTreeSet<ModuleValueIdentity>,
    function_candidates: BTreeSet<ModuleValueTarget>,
}

impl Clone for BareModuleValueExposure {
    fn clone(&self) -> Self {
        record_bare_module_value_exposure_identity_copies(
            self.candidates.len() + self.active.len() + self.function_candidates.len(),
        );
        Self {
            candidates: self.candidates.clone(),
            active: self.active.clone(),
            function_candidates: self.function_candidates.clone(),
        }
    }
}

enum BareModuleValueSelection {
    Missing,
    Ambiguous,
    Available(ModuleValueIdentity),
}

#[cfg(test)]
thread_local! {
    static BARE_MODULE_VALUE_EXPOSURE_WORK: std::cell::Cell<BareModuleValueExposureWork> =
        const { std::cell::Cell::new(BareModuleValueExposureWork::ZERO) };
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BareModuleValueExposureWork {
    pub(crate) index_entries: usize,
    pub(crate) materialized_exposures: usize,
    pub(crate) reverse_index_entries: usize,
    pub(crate) candidate_target_checks: usize,
    pub(crate) cache_probes: usize,
    pub(crate) cache_entries: usize,
    pub(crate) selections: usize,
    pub(crate) result_selections: usize,
    pub(crate) exposure_identity_copies: usize,
}

#[cfg(test)]
impl BareModuleValueExposureWork {
    const ZERO: Self = Self {
        index_entries: 0,
        materialized_exposures: 0,
        reverse_index_entries: 0,
        candidate_target_checks: 0,
        cache_probes: 0,
        cache_entries: 0,
        selections: 0,
        result_selections: 0,
        exposure_identity_copies: 0,
    };
}

#[cfg(test)]
pub(crate) fn reset_bare_module_value_exposure_work() {
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| work.set(BareModuleValueExposureWork::ZERO));
}

#[cfg(test)]
pub(crate) fn take_bare_module_value_exposure_work() -> BareModuleValueExposureWork {
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| work.replace(BareModuleValueExposureWork::ZERO))
}

fn record_bare_module_value_materialized_exposure() {
    #[cfg(test)]
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| {
        let mut value = work.get();
        value.materialized_exposures += 1;
        work.set(value);
    });
}

fn record_bare_module_value_index_entry() {
    #[cfg(test)]
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| {
        let mut value = work.get();
        value.index_entries += 1;
        work.set(value);
    });
}

fn record_bare_module_value_candidate_target_check() {
    #[cfg(test)]
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| {
        let mut value = work.get();
        value.candidate_target_checks += 1;
        work.set(value);
    });
}

fn record_bare_module_value_selection() {
    #[cfg(test)]
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| {
        let mut value = work.get();
        value.selections += 1;
        work.set(value);
    });
}

fn record_bare_module_value_cache_probe() {
    #[cfg(test)]
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| {
        let mut value = work.get();
        value.cache_probes += 1;
        work.set(value);
    });
}

fn record_bare_module_value_result_selection() {
    #[cfg(test)]
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| {
        let mut value = work.get();
        value.result_selections += 1;
        work.set(value);
    });
}

fn record_bare_module_value_exposure_identity_copies(count: usize) {
    #[cfg(test)]
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| {
        let mut value = work.get();
        value.exposure_identity_copies += count;
        work.set(value);
    });
    #[cfg(not(test))]
    let _ = count;
}

fn record_bare_module_value_reverse_index_entry() {
    #[cfg(test)]
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| {
        let mut value = work.get();
        value.reverse_index_entries += 1;
        work.set(value);
    });
}

fn record_bare_module_value_cache_entry() {
    #[cfg(test)]
    BARE_MODULE_VALUE_EXPOSURE_WORK.with(|work| {
        let mut value = work.get();
        value.cache_entries += 1;
        work.set(value);
    });
}

#[cfg(test)]
thread_local! {
    static MODULE_VALUE_AMBIGUITY_PROVENANCE_WORK:
        std::cell::Cell<ModuleValueAmbiguityProvenanceWork> =
        const { std::cell::Cell::new(ModuleValueAmbiguityProvenanceWork::ZERO) };
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ModuleValueAmbiguityProvenanceWork {
    pub(crate) index_construction_visits: usize,
    pub(crate) candidate_provenance_visits: usize,
}

#[cfg(test)]
impl ModuleValueAmbiguityProvenanceWork {
    const ZERO: Self = Self {
        index_construction_visits: 0,
        candidate_provenance_visits: 0,
    };
}

#[cfg(test)]
pub(crate) fn reset_module_value_ambiguity_provenance_work() {
    MODULE_VALUE_AMBIGUITY_PROVENANCE_WORK
        .with(|work| work.set(ModuleValueAmbiguityProvenanceWork::ZERO));
}

#[cfg(test)]
pub(crate) fn take_module_value_ambiguity_provenance_work() -> ModuleValueAmbiguityProvenanceWork {
    MODULE_VALUE_AMBIGUITY_PROVENANCE_WORK
        .with(|work| work.replace(ModuleValueAmbiguityProvenanceWork::ZERO))
}

fn record_module_value_ambiguity_provenance_index_visit() {
    #[cfg(test)]
    MODULE_VALUE_AMBIGUITY_PROVENANCE_WORK.with(|work| {
        let mut value = work.get();
        value.index_construction_visits += 1;
        work.set(value);
    });
}

fn record_module_value_ambiguity_candidate_provenance_visit() {
    #[cfg(test)]
    MODULE_VALUE_AMBIGUITY_PROVENANCE_WORK.with(|work| {
        let mut value = work.get();
        value.candidate_provenance_visits += 1;
        work.set(value);
    });
}

#[cfg(test)]
thread_local! {
    static QUALIFIED_MODULE_VALUE_IMPORT_WORK: std::cell::Cell<QualifiedModuleValueImportWork> = const { std::cell::Cell::new(QualifiedModuleValueImportWork::ZERO) };
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct QualifiedModuleValueImportWork {
    pub(crate) index_build: usize,
    pub(crate) target_classification: usize,
    pub(crate) member_materialization: usize,
    pub(crate) same_owner_blocking: usize,
    pub(crate) selection: usize,
    pub(crate) visibility: usize,
}

#[cfg(test)]
impl QualifiedModuleValueImportWork {
    const ZERO: Self = Self {
        index_build: 0,
        target_classification: 0,
        member_materialization: 0,
        same_owner_blocking: 0,
        selection: 0,
        visibility: 0,
    };
}

#[cfg(test)]
pub(crate) fn reset_qualified_module_value_import_work() {
    QUALIFIED_MODULE_VALUE_IMPORT_WORK.with(|work| work.set(QualifiedModuleValueImportWork::ZERO));
}

#[cfg(test)]
pub(crate) fn take_qualified_module_value_import_work() -> QualifiedModuleValueImportWork {
    QUALIFIED_MODULE_VALUE_IMPORT_WORK
        .with(|work| work.replace(QualifiedModuleValueImportWork::ZERO))
}

fn record_qualified_module_value_import_build_work() {
    #[cfg(test)]
    QUALIFIED_MODULE_VALUE_IMPORT_WORK.with(|work| {
        let mut value = work.get();
        value.index_build += 1;
        work.set(value);
    });
}

fn record_qualified_module_value_target_classification_work() {
    #[cfg(test)]
    QUALIFIED_MODULE_VALUE_IMPORT_WORK.with(|work| {
        let mut value = work.get();
        value.target_classification += 1;
        work.set(value);
    });
}

fn record_qualified_module_value_same_owner_work() {
    #[cfg(test)]
    QUALIFIED_MODULE_VALUE_IMPORT_WORK.with(|work| {
        let mut value = work.get();
        value.same_owner_blocking += 1;
        work.set(value);
    });
}

fn record_qualified_module_value_selection_work() {
    #[cfg(test)]
    QUALIFIED_MODULE_VALUE_IMPORT_WORK.with(|work| {
        let mut value = work.get();
        value.selection += 1;
        work.set(value);
    });
}

fn record_qualified_module_value_visibility_work() {
    #[cfg(test)]
    QUALIFIED_MODULE_VALUE_IMPORT_WORK.with(|work| {
        let mut value = work.get();
        value.visibility += 1;
        work.set(value);
    });
}

#[cfg(test)]
thread_local! {
    static ANNOTATION_NAMED_SYMBOL_INDEX_WORK: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

#[cfg(test)]
pub(crate) fn reset_annotation_named_symbol_index_work() {
    ANNOTATION_NAMED_SYMBOL_INDEX_WORK.set((0, 0));
}

#[cfg(test)]
pub(crate) fn take_annotation_named_symbol_index_work() -> (usize, usize) {
    ANNOTATION_NAMED_SYMBOL_INDEX_WORK.replace((0, 0))
}

fn record_annotation_named_symbol_index_entry() {
    #[cfg(test)]
    ANNOTATION_NAMED_SYMBOL_INDEX_WORK.update(|(entries, lookups)| (entries + 1, lookups));
}

fn record_annotation_named_symbol_index_lookup() {
    #[cfg(test)]
    ANNOTATION_NAMED_SYMBOL_INDEX_WORK.update(|(entries, lookups)| (entries, lookups + 1));
}

#[cfg(test)]
thread_local! {
    static SCHEMA_SYMBOL_INDEX_WORK: std::cell::Cell<SchemaSymbolIndexWork> =
        const { std::cell::Cell::new(SchemaSymbolIndexWork::ZERO) };
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SchemaSymbolIndexWork {
    pub(crate) schema_entries: usize,
    pub(crate) alias_entries: usize,
    pub(crate) schema_lookups: usize,
    pub(crate) alias_lookups: usize,
}

#[cfg(test)]
impl SchemaSymbolIndexWork {
    const ZERO: Self = Self {
        schema_entries: 0,
        alias_entries: 0,
        schema_lookups: 0,
        alias_lookups: 0,
    };

    pub(crate) fn total(self) -> usize {
        self.schema_entries + self.alias_entries + self.schema_lookups + self.alias_lookups
    }
}

#[cfg(test)]
pub(crate) fn reset_schema_symbol_index_work() {
    SCHEMA_SYMBOL_INDEX_WORK.set(SchemaSymbolIndexWork::ZERO);
}

#[cfg(test)]
pub(crate) fn take_schema_symbol_index_work() -> SchemaSymbolIndexWork {
    SCHEMA_SYMBOL_INDEX_WORK.replace(SchemaSymbolIndexWork::ZERO)
}

pub(super) fn record_schema_symbol_index_entry(alias: bool) {
    #[cfg(test)]
    SCHEMA_SYMBOL_INDEX_WORK.update(|mut work| {
        if alias {
            work.alias_entries += 1;
        } else {
            work.schema_entries += 1;
        }
        work
    });
    #[cfg(not(test))]
    let _ = alias;
}

pub(super) fn record_schema_symbol_index_lookup(alias: bool) {
    #[cfg(test)]
    SCHEMA_SYMBOL_INDEX_WORK.update(|mut work| {
        if alias {
            work.alias_lookups += 1;
        } else {
            work.schema_lookups += 1;
        }
        work
    });
    #[cfg(not(test))]
    let _ = alias;
}

fn named_type_symbol_index(
    symbols: &[NamedSymbol],
) -> HashMap<NamedTypeSymbolKey, NamedTypeSymbolVisibility> {
    let mut index = HashMap::new();
    for symbol in symbols {
        record_annotation_named_symbol_index_entry();
        let visibility = index
            .entry((
                symbol.package_name.clone(),
                symbol.module_name.clone(),
                symbol.name.clone(),
            ))
            .or_insert_with(NamedTypeSymbolVisibility::default);
        visibility.present = true;
        visibility.public |= symbol.visibility() == Visibility::Public;
    }
    index
}

fn function_publication_key(function: &FunctionSignature) -> FunctionPublicationKey {
    (
        function.package_name.clone(),
        function.module_name.clone(),
        function.name.clone(),
        function.span.file.clone(),
        function.span.start.offset,
        function.span.end.offset,
    )
}

fn source_function_publication_key(function: &Function) -> FunctionPublicationKey {
    (
        function.package_name.clone(),
        function.module_name.clone(),
        function.name.clone().unwrap_or_default(),
        function.span.file.clone(),
        function.span.start.offset,
        function.span.end.offset,
    )
}

#[cfg(test)]
thread_local! {
    static TYPE_PARAMETER_INDEX_ENTRIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static FUNCTION_TYPE_PARAMETER_PROVENANCE_WORK: std::cell::Cell<(usize, usize)> =
        const { std::cell::Cell::new((0, 0)) };
}

#[cfg(test)]
pub(crate) fn reset_function_type_parameter_provenance_work() {
    FUNCTION_TYPE_PARAMETER_PROVENANCE_WORK.set((0, 0));
}

#[cfg(test)]
pub(crate) fn take_function_type_parameter_provenance_work() -> (usize, usize) {
    FUNCTION_TYPE_PARAMETER_PROVENANCE_WORK.replace((0, 0))
}

fn function_type_parameter_provenance_index(
    functions: &[FunctionSignature],
) -> HashMap<String, (usize, usize)> {
    let mut index = HashMap::new();
    for (function_index, function) in functions.iter().enumerate() {
        for (parameter_index, parameter) in function.type_parameters.iter().enumerate() {
            #[cfg(test)]
            FUNCTION_TYPE_PARAMETER_PROVENANCE_WORK
                .update(|(entries, probes)| (entries + 1, probes));
            index
                .entry(parameter.identity.clone())
                .or_insert((function_index, parameter_index));
        }
    }
    index
}

pub(crate) struct TypeParameterIdentityContext<'a> {
    type_parameters: Option<&'a [String]>,
    positions: std::cell::OnceCell<HashMap<String, (usize, String)>>,
    lookups: Option<std::cell::Cell<usize>>,
}

#[cfg(test)]
thread_local! {
    static TYPE_PARAMETER_CONTEXT_WORK: std::cell::Cell<(usize, usize)> =
        const { std::cell::Cell::new((0, 0)) };
}

#[cfg(test)]
pub(crate) fn reset_type_parameter_context_work() {
    TYPE_PARAMETER_CONTEXT_WORK.set((0, 0));
}

#[cfg(test)]
pub(crate) fn take_type_parameter_context_work() -> (usize, usize) {
    TYPE_PARAMETER_CONTEXT_WORK.replace((0, 0))
}

fn record_type_parameter_context(name_count: usize) {
    #[cfg(test)]
    TYPE_PARAMETER_CONTEXT_WORK.update(|(contexts, names)| (contexts + 1, names + name_count));
    #[cfg(not(test))]
    let _ = name_count;
}

impl<'a> TypeParameterIdentityContext<'a> {
    pub(crate) fn new(type_parameters: &'a [String]) -> Self {
        Self::with_lookup_recording(type_parameters, false)
    }

    pub(crate) fn recording(type_parameters: &'a [String]) -> Self {
        Self::with_lookup_recording(type_parameters, true)
    }

    fn with_lookup_recording(type_parameters: &'a [String], record_lookups: bool) -> Self {
        record_type_parameter_context(type_parameters.len());
        Self {
            type_parameters: Some(type_parameters),
            positions: std::cell::OnceCell::new(),
            lookups: record_lookups.then(|| std::cell::Cell::new(0)),
        }
    }

    pub(crate) fn ordinal(&self, name: &str) -> Option<usize> {
        if let Some(lookups) = &self.lookups {
            lookups.set(lookups.get() + 1);
        }
        self.positions().get(name).map(|(ordinal, _)| *ordinal)
    }

    fn positions(&self) -> &HashMap<String, (usize, String)> {
        // Most payload annotations never inspect a type-parameter identity.
        // Building the full index for each such field makes wide ADTs quadratic.
        self.positions.get_or_init(|| {
            let type_parameters = self
                .type_parameters
                .expect("an uninitialized index needs retained type parameters");
            #[cfg(test)]
            TYPE_PARAMETER_INDEX_ENTRIES
                .set(TYPE_PARAMETER_INDEX_ENTRIES.get() + type_parameters.len());
            type_parameters
                .iter()
                .enumerate()
                .map(|(index, parameter)| {
                    (
                        parameter.clone(),
                        (index, format!("type-parameter:{index}")),
                    )
                })
                .collect()
        })
    }

    pub(crate) fn identity(&self, name: &str) -> Option<String> {
        if let Some(lookups) = &self.lookups {
            lookups.set(lookups.get() + 1);
        }
        self.positions()
            .get(name)
            .map(|(_, identity)| identity.clone())
    }

    pub(crate) fn for_function(function: &'a veln_ast::Function) -> Self {
        record_type_parameter_context(function.type_binders.len());
        Self {
            type_parameters: None,
            positions: std::cell::OnceCell::from(
                function
                    .type_binders
                    .iter()
                    .enumerate()
                    .map(|(ordinal, parameter)| {
                        (
                            parameter.name.clone(),
                            (ordinal, function_type_parameter_identity(function, ordinal)),
                        )
                    })
                    .collect::<HashMap<_, _>>(),
            ),
            lookups: None,
        }
    }

    pub(crate) fn function_parameters(
        function: &veln_ast::Function,
    ) -> Vec<crate::types::signatures::FunctionTypeParameter> {
        function
            .type_binders
            .iter()
            .enumerate()
            .map(
                |(ordinal, binder)| crate::types::signatures::FunctionTypeParameter {
                    name: binder.name.clone(),
                    ordinal,
                    identity: function_type_parameter_identity(function, ordinal),
                    span: binder.span.clone(),
                },
            )
            .collect()
    }

    pub(crate) fn is_identity(identity: &str) -> bool {
        identity.starts_with("type-parameter:")
    }

    pub(crate) fn name_count(&self) -> usize {
        self.positions().len()
    }

    pub(crate) fn lookup_count(&self) -> usize {
        self.lookups.as_ref().map_or(0, std::cell::Cell::get)
    }

    #[cfg(test)]
    pub(crate) fn reset_index_entries() {
        TYPE_PARAMETER_INDEX_ENTRIES.set(0);
    }

    #[cfg(test)]
    pub(crate) fn take_index_entries() -> usize {
        TYPE_PARAMETER_INDEX_ENTRIES.replace(0)
    }
}

fn function_type_parameter_identity(function: &veln_ast::Function, ordinal: usize) -> String {
    fn push_optional_component(output: &mut String, component: Option<&str>) {
        match component {
            Some(component) => {
                output.push('s');
                output.push_str(&component.len().to_string());
                output.push(':');
                output.push_str(component);
            }
            None => output.push('n'),
        }
    }

    let span = function.span.resolved_or_generated();
    let mut identity = String::from("type-parameter:");
    push_optional_component(&mut identity, function.package_name.as_deref());
    push_optional_component(&mut identity, function.module_name.as_deref());
    push_optional_component(&mut identity, Some(span.file.as_str()));
    identity.push('o');
    identity.push_str(&span.start.offset.to_string());
    identity.push(':');
    identity.push_str(&span.end.offset.to_string());
    identity.push(':');
    identity.push_str(&ordinal.to_string());
    identity
}

mod effect_handlers;
mod facts;
mod recursive_groups;

#[cfg(test)]
pub(crate) fn reset_recovery_fact_declaration_visits() {
    facts::reset_recovery_fact_declaration_visits();
}

#[cfg(test)]
pub(crate) fn take_recovery_fact_declaration_visits() -> usize {
    facts::take_recovery_fact_declaration_visits()
}
mod quarantined_imports;
mod refinement_case_recovery;
mod refinements;
mod standard_subset;

#[derive(Clone)]
pub(crate) struct TypeEnvironment {
    module_values: Vec<ModuleValueSignature>,
    module_values_by_identity: HashMap<ModuleValueIdentity, ModuleValueIndex>,
    bare_module_value_exports: HashMap<String, BTreeMap<ModuleValueTarget, ModuleValueIdentity>>,
    bare_function_exports: HashMap<String, BTreeSet<ModuleValueTarget>>,
    bare_module_value_import_targets: HashMap<ModuleValueOwner, BTreeSet<ModuleValueTarget>>,
    module_value_import_owners: HashMap<ModuleValueTarget, BTreeSet<ModuleValueOwner>>,
    representative_bare_module_value_imports: HashMap<ModuleValueImportKey, UseDecl>,
    bare_module_value_cache:
        Arc<std::sync::RwLock<HashMap<BareModuleValueKey, BareModuleValueExposure>>>,
    qualified_module_value_imports:
        HashMap<QualifiedModuleValueKey, QualifiedModuleValueImportSelection>,
    exact_module_value_imports: HashSet<QualifiedModuleValueKey>,
    blocked_exact_module_value_imports: HashSet<QualifiedModuleValueKey>,
    public_module_value_identities: HashSet<ModuleValueIdentity>,
    explicit_generic_declarations: HashSet<FunctionPublicationKey>,
    recursive_groups: HashMap<FunctionPublicationKey, usize>,
    functions: Vec<FunctionSignature>,
    functions_by_name: HashMap<String, Vec<usize>>,
    function_type_parameters_by_identity: HashMap<String, (usize, usize)>,
    unpublished_functions: HashSet<FunctionPublicationKey>,
    function_recovery_signatures: Vec<FunctionSignature>,
    function_recoveries: BTreeMap<FunctionRecoveryKey, usize>,
    constructor_recoveries: BTreeMap<ConstructorRecoveryKey, usize>,
    import_constructor_recoveries: BTreeMap<ImportConstructorRecoveryKey, usize>,
    effects: Vec<EffectSignature>,
    handlers: Vec<HandlerSignature>,
    schema_symbols: SchemaSymbolTable,
    type_symbols: Vec<NamedSymbol>,
    type_symbol_index: HashMap<NamedTypeSymbolKey, NamedTypeSymbolVisibility>,
    pub(crate) uses: Arc<[UseDecl]>,
    resolution_use_index: Arc<std::sync::OnceLock<ResolutionUseIndex>>,
    quarantined_uses: Vec<UseDecl>,
    invalid_names: Vec<InvalidName>,
    pub(crate) adts: Arc<AdtRegistry>,
    companion_function_access_targets: BTreeMap<String, String>,
    companion_module_value_access_targets: HashMap<ResolvedImportOwner, ResolvedImportOwner>,
    companion_schema_access_targets: BTreeMap<String, String>,
    companion_effect_access_targets: BTreeMap<String, CompanionAccessTarget>,
}

pub(crate) struct VariantRefinementBaseFailure {
    pub(crate) reason: &'static str,
    pub(crate) resolved_identity: String,
    pub(crate) declaration_span: Option<SourceSpan>,
    pub(crate) related_kind: &'static str,
    pub(crate) provider: Option<&'static str>,
    pub(crate) related_message: String,
}

impl TypeEnvironment {
    // Import scope is immutable within an environment. Share owner-filtered
    // views across declaration checks and environment clones.
    pub(crate) fn resolution_uses_in_owner(
        &self,
        module: Option<&str>,
        package: Option<&str>,
    ) -> Arc<[UseDecl]> {
        #[cfg(test)]
        RESOLUTION_USE_WORK.update(|mut work| {
            work.owner_lookups += 1;
            work
        });
        let index = self.resolution_use_index.get_or_init(|| {
            let mut grouped = HashMap::<ResolvedImportOwner, Vec<UseDecl>>::new();
            for use_decl in self.uses.iter() {
                #[cfg(test)]
                RESOLUTION_USE_WORK.update(|mut work| {
                    work.scanned_imports += 1;
                    work
                });
                grouped
                    .entry(use_decl.resolved_owner())
                    .or_default()
                    .push(use_decl.clone());
            }
            ResolutionUseIndex {
                by_owner: grouped
                    .into_iter()
                    .map(|(owner, uses)| (owner, uses.into()))
                    .collect(),
                empty: Arc::default(),
            }
        });
        let owner = ResolvedImportOwner {
            package: package.map(str::to_string),
            module: module.map(str::to_string),
        };
        Arc::clone(index.by_owner.get(&owner).unwrap_or(&index.empty))
    }

    #[cfg(test)]
    pub(crate) fn reset_resolution_use_work() {
        RESOLUTION_USE_WORK.set(ResolutionUseWork::default());
    }

    #[cfg(test)]
    pub(crate) fn resolution_use_work() -> ResolutionUseWork {
        RESOLUTION_USE_WORK.get()
    }

    pub(crate) fn quarantine_module_values(&mut self, invalid: &BTreeSet<ModuleValueIdentity>) {
        crate::analysis::record_module_value_exposure_rebuild(
            self.module_values.len() + self.uses.len(),
        );
        for value in &mut self.module_values {
            value.available = value.declaration.name.as_ref().is_some_and(|name| {
                !invalid.contains(&(
                    value.declaration.package_name.clone(),
                    value.declaration.module_name.clone(),
                    name.clone(),
                ))
            });
        }
        self.rebuild_module_value_exposures();
    }

    pub(crate) fn set_module_value_availability(
        &mut self,
        identity: &ModuleValueIdentity,
        available: bool,
    ) -> BTreeSet<ModuleValueOwner> {
        let Some(ModuleValueIndex::Unique(index)) = self.module_values_by_identity.get(identity)
        else {
            return BTreeSet::new();
        };
        let value = &mut self.module_values[*index];
        if value.available == available {
            return BTreeSet::new();
        }
        value.available = available;
        crate::analysis::record_module_value_availability_update();
        if value.declaration.visibility == Visibility::Public {
            if available {
                self.public_module_value_identities.insert(identity.clone());
            } else {
                self.public_module_value_identities.remove(identity);
            }
        }
        self.bare_module_value_cache = Arc::new(std::sync::RwLock::new(HashMap::new()));
        self.module_value_import_owners
            .get(&(identity.0.clone(), identity.1.clone()))
            .cloned()
            .unwrap_or_default()
    }

    fn rebuild_module_value_exposures(&mut self) {
        self.public_module_value_identities =
            facts::public_module_value_identities(&self.module_values);
        self.qualified_module_value_imports =
            facts::qualified_module_value_import_index(&self.uses);
        let indexes = facts::bare_module_value_indexes(
            &self.module_values,
            &self.functions,
            &self.unpublished_functions,
            &self.uses,
        );
        self.bare_module_value_exports = indexes.module_values;
        self.bare_function_exports = indexes.functions;
        self.bare_module_value_import_targets = indexes.targets_by_owner;
        self.module_value_import_owners = indexes.owners_by_target;
        self.representative_bare_module_value_imports = indexes.representative_imports;
        self.bare_module_value_cache = Arc::new(std::sync::RwLock::new(HashMap::new()));
    }

    pub(crate) fn module_value_path_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> ModuleValueLookup<'_> {
        let Some((name, _)) = segments.split_last() else {
            return ModuleValueLookup::Missing;
        };
        if let Some(value) =
            self.same_owner_module_value(segments, name, current_module, current_package)
        {
            return value;
        }

        if segments.len() == 1 {
            return self.bare_module_value_in_owner(name, current_module, current_package);
        }

        self.qualified_module_value_in_owner(segments, name, current_module, current_package)
    }

    pub(crate) fn module_value_ambiguity_candidates(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Vec<ModuleValueAmbiguityCandidate> {
        let Some((name, _)) = segments.split_last() else {
            return Vec::new();
        };
        if segments.len() > 1 {
            let module_path = segments[..segments.len() - 1].join("::");
            return self.qualified_module_value_ambiguity_candidates(
                ResolvedImportOwner {
                    package: current_package.map(str::to_owned),
                    module: current_module.map(str::to_owned),
                },
                module_path,
            );
        }

        let owner = (
            current_package.map(str::to_owned),
            current_module.map(str::to_owned),
        );
        self.bare_module_value_ambiguity_candidates(name, owner)
    }

    fn qualified_module_value_ambiguity_candidates(
        &self,
        owner: ResolvedImportOwner,
        module_path: String,
    ) -> Vec<ModuleValueAmbiguityCandidate> {
        let Some(QualifiedModuleValueImportSelection::Ambiguous(imports)) = self
            .qualified_module_value_imports
            .get(&(owner, module_path))
        else {
            return Vec::new();
        };
        imports
            .iter()
            .map(|use_decl| {
                let target = use_decl.resolved_target();
                ModuleValueAmbiguityCandidate {
                    kind: ModuleValueAmbiguityCandidateKind::ImportTarget,
                    package_name: target.package,
                    module_name: target.module,
                    alias: if use_decl.alias.is_empty() {
                        use_decl.written_name.clone()
                    } else {
                        use_decl.alias.clone()
                    },
                    span: use_decl.span.clone(),
                }
            })
            .collect()
    }

    fn bare_module_value_ambiguity_candidates(
        &self,
        name: &str,
        owner: ModuleValueOwner,
    ) -> Vec<ModuleValueAmbiguityCandidate> {
        let key = (owner.0.clone(), owner.1.clone(), name.to_owned());
        let Some(exposure) = self.materialize_bare_module_value_exposure(&key) else {
            return Vec::new();
        };
        let mut candidates = Vec::new();
        let module_values = exposure.active.into_iter().map(|identity| {
            (
                (identity.0, identity.1),
                ModuleValueAmbiguityCandidateKind::ModuleValue,
            )
        });
        let functions = exposure
            .function_candidates
            .into_iter()
            .map(|target| (target, ModuleValueAmbiguityCandidateKind::Function));
        for (target, kind) in module_values.chain(functions) {
            if let Some(candidate) = self.bare_ambiguity_candidate(&owner, target, kind) {
                candidates.push(candidate);
            }
        }
        candidates.sort_by(|left, right| {
            (
                &left.package_name,
                &left.module_name,
                left.kind,
                &left.alias,
                left.span.start.offset,
            )
                .cmp(&(
                    &right.package_name,
                    &right.module_name,
                    right.kind,
                    &right.alias,
                    right.span.start.offset,
                ))
        });
        candidates
    }

    fn bare_ambiguity_candidate(
        &self,
        owner: &ModuleValueOwner,
        target: ModuleValueTarget,
        kind: ModuleValueAmbiguityCandidateKind,
    ) -> Option<ModuleValueAmbiguityCandidate> {
        let use_decl = self.ambiguity_import_for_target(owner, &target)?;
        Some(ModuleValueAmbiguityCandidate {
            kind,
            package_name: target.0,
            module_name: target.1.unwrap_or_default(),
            alias: use_decl.alias.clone(),
            span: use_decl.span.clone(),
        })
    }

    fn ambiguity_import_for_target(
        &self,
        owner: &ModuleValueOwner,
        target: &ModuleValueTarget,
    ) -> Option<&UseDecl> {
        record_module_value_ambiguity_candidate_provenance_visit();
        self.representative_bare_module_value_imports
            .get(&(owner.clone(), target.clone()))
    }

    pub(crate) fn module_value_dependency_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueDependency> {
        if let [name] = segments
            && self
                .same_owner_module_value(segments, name, current_module, current_package)
                .is_none()
            && !self.functions_named(name).any(|function| {
                function.module_name.as_deref() == current_module
                    && function.package_name.as_deref() == current_package
            })
        {
            let owner = (
                current_package.map(str::to_owned),
                current_module.map(str::to_owned),
            );
            if self.bare_module_value_import_targets.contains_key(&owner) {
                return Some(ModuleValueDependency::BareExposure((
                    owner.0,
                    owner.1,
                    name.clone(),
                )));
            }
        }
        self.module_value_dependency_identity_in_owner(segments, current_module, current_package)
            .map(ModuleValueDependency::Identity)
    }

    pub(crate) fn module_value_candidates_for_bare_exposure(
        &self,
        key: &BareModuleValueExposureIdentity,
    ) -> BTreeSet<ModuleValueIdentity> {
        // Include unavailable and ambiguous candidates: either transition can
        // change the declaration selected by the logical exposure.
        self.materialize_bare_module_value_exposure(key)
            .map(|exposure| exposure.candidates)
            .unwrap_or_default()
    }

    pub(crate) fn module_value_dependency_identity_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueIdentity> {
        let (name, _) = segments.split_last()?;
        if self.same_module_value_path_matches_in_owner(segments, current_module, current_package) {
            let identity = (
                current_package.map(str::to_owned),
                current_module.map(str::to_owned),
                name.clone(),
            );
            match self.module_values_by_identity.get(&identity) {
                Some(ModuleValueIndex::Unique(_)) => return Some(identity),
                Some(ModuleValueIndex::Collision) => return None,
                None => {}
            }
        }
        if segments.len() == 1 {
            return self.bare_module_value_dependency_identity(
                name,
                current_module,
                current_package,
            );
        }

        self.qualified_module_value_dependency_identity(
            segments,
            name,
            current_module,
            current_package,
        )
    }

    fn bare_module_value_dependency_identity(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueIdentity> {
        if self.functions_named(name).any(|function| {
            function.module_name.as_deref() == current_module
                && function.package_name.as_deref() == current_package
        }) {
            return None;
        }
        let key = (
            current_package.map(str::to_owned),
            current_module.map(str::to_owned),
            name.to_owned(),
        );
        let exposure = self.materialize_bare_module_value_exposure(&key)?;
        if !exposure.function_candidates.is_empty() {
            return None;
        }
        let identity = if exposure.active.len() == 1 {
            exposure.active.into_iter().next()
        } else if exposure.active.is_empty() && exposure.candidates.len() == 1 {
            exposure.candidates.into_iter().next()
        } else {
            None
        };
        identity.filter(|identity| {
            matches!(
                self.module_values_by_identity.get(identity),
                Some(ModuleValueIndex::Unique(_))
            )
        })
    }

    fn qualified_module_value_dependency_identity(
        &self,
        segments: &[String],
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueIdentity> {
        let module_path = segments[..segments.len() - 1].join("::");
        let owner = veln_ast::ResolvedImportOwner {
            package: current_package.map(str::to_owned),
            module: current_module.map(str::to_owned),
        };
        let key = (owner, module_path);
        if self.blocked_exact_module_value_imports.contains(&key)
            && !self.exact_module_value_imports.contains(&key)
        {
            return None;
        }
        let QualifiedModuleValueImportSelection::Unique(use_decl) =
            self.qualified_module_value_imports.get(&key)?
        else {
            return None;
        };
        let identity = (
            use_decl.resolved_target().package,
            Some(use_decl.name.clone()),
            name.to_owned(),
        );
        let ModuleValueIndex::Unique(index) = self.module_values_by_identity.get(&identity)? else {
            return None;
        };
        let value = &self.module_values[*index];
        (value.declaration.visibility == Visibility::Public
            || self.companion_private_module_value_access_allowed(
                use_decl,
                current_module,
                current_package,
            ))
        .then_some(identity)
    }

    fn same_owner_module_value<'a>(
        &'a self,
        segments: &[String],
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueLookup<'a>> {
        self.same_module_value_path_matches_in_owner(segments, current_module, current_package)
            .then(|| {
                self.module_values_by_identity.get(&(
                    current_package.map(str::to_owned),
                    current_module.map(str::to_owned),
                    name.to_owned(),
                ))
            })
            .flatten()
            .map(|index| self.module_value_at_index(*index))
    }

    fn bare_module_value_in_owner(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> ModuleValueLookup<'_> {
        if self.functions_named(name).any(|function| {
            function.module_name.as_deref() == current_module
                && function.package_name.as_deref() == current_package
        }) {
            return ModuleValueLookup::Missing;
        }
        let key = (
            current_package.map(str::to_owned),
            current_module.map(str::to_owned),
            name.to_owned(),
        );
        record_bare_module_value_cache_probe();
        let cached_selection = {
            let cache = self
                .bare_module_value_cache
                .read()
                .expect("bare module value cache read");
            cache.get(&key).map(Self::select_bare_module_value_exposure)
        };
        let selection = if let Some(selection) = cached_selection {
            selection
        } else {
            let Some(exposure) = self.materialize_bare_module_value_exposure(&key) else {
                record_bare_module_value_result_selection();
                return ModuleValueLookup::Missing;
            };
            let selection = Self::select_bare_module_value_exposure(&exposure);
            record_bare_module_value_cache_entry();
            self.bare_module_value_cache
                .write()
                .expect("bare module value cache write")
                .insert(key, exposure);
            selection
        };
        record_bare_module_value_result_selection();
        match selection {
            BareModuleValueSelection::Missing => ModuleValueLookup::Missing,
            BareModuleValueSelection::Ambiguous => ModuleValueLookup::Ambiguous,
            BareModuleValueSelection::Available(identity) => self
                .module_values_by_identity
                .get(&identity)
                .map_or(ModuleValueLookup::Missing, |index| {
                    self.module_value_at_index(*index)
                }),
        }
    }

    fn select_bare_module_value_exposure(
        exposure: &BareModuleValueExposure,
    ) -> BareModuleValueSelection {
        if exposure.active.len() > 1
            || (!exposure.function_candidates.is_empty() && !exposure.active.is_empty())
        {
            BareModuleValueSelection::Ambiguous
        } else if let Some(identity) = exposure.active.first() {
            BareModuleValueSelection::Available(identity.clone())
        } else {
            BareModuleValueSelection::Missing
        }
    }

    fn materialize_bare_module_value_exposure(
        &self,
        key: &BareModuleValueKey,
    ) -> Option<BareModuleValueExposure> {
        let owner = (key.0.clone(), key.1.clone());
        let targets = self.bare_module_value_import_targets.get(&owner)?;
        let mut exposure = BareModuleValueExposure {
            candidates: BTreeSet::new(),
            active: BTreeSet::new(),
            function_candidates: BTreeSet::new(),
        };
        record_bare_module_value_selection();
        if let Some(exports) = self.bare_module_value_exports.get(&key.2) {
            if exports.len() <= targets.len() {
                for (target, identity) in exports {
                    record_bare_module_value_candidate_target_check();
                    if targets.contains(target) {
                        self.add_bare_module_value_candidate(&mut exposure, identity);
                    }
                }
            } else {
                for target in targets {
                    record_bare_module_value_candidate_target_check();
                    if let Some(identity) = exports.get(target) {
                        self.add_bare_module_value_candidate(&mut exposure, identity);
                    }
                }
            }
        }
        if let Some(exports) = self.bare_function_exports.get(&key.2) {
            if exports.len() <= targets.len() {
                for target in exports {
                    record_bare_module_value_candidate_target_check();
                    if targets.contains(target) {
                        exposure.function_candidates.insert(target.clone());
                    }
                }
            } else {
                for target in targets {
                    record_bare_module_value_candidate_target_check();
                    if exports.contains(target) {
                        exposure.function_candidates.insert(target.clone());
                    }
                }
            }
        }
        (!exposure.candidates.is_empty()).then_some(exposure)
    }

    fn add_bare_module_value_candidate(
        &self,
        exposure: &mut BareModuleValueExposure,
        identity: &ModuleValueIdentity,
    ) {
        record_bare_module_value_materialized_exposure();
        exposure.candidates.insert(identity.clone());
        if self.public_module_value_identities.contains(identity) {
            exposure.active.insert(identity.clone());
        }
    }

    fn qualified_module_value_in_owner(
        &self,
        segments: &[String],
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> ModuleValueLookup<'_> {
        let module_path = segments[..segments.len() - 1].join("::");
        let owner = veln_ast::ResolvedImportOwner {
            package: current_package.map(str::to_string),
            module: current_module.map(str::to_string),
        };
        let key = (owner, module_path);
        record_qualified_module_value_selection_work();
        let exact_path_is_blocked = self.blocked_exact_module_value_imports.contains(&key);
        record_qualified_module_value_selection_work();
        let selection = self.qualified_module_value_imports.get(&key);
        if exact_path_is_blocked && !self.exact_module_value_imports.contains(&key) {
            return ModuleValueLookup::Missing;
        }
        // A blocked exact path with selectable package-distinct exact targets remains
        // ambiguous. Without one, return above instead of using an implicit or local
        // fallback.
        let Some(selection) = selection else {
            return ModuleValueLookup::Missing;
        };
        let use_decl = match selection {
            QualifiedModuleValueImportSelection::Unique(use_decl) => use_decl,
            QualifiedModuleValueImportSelection::Ambiguous(_) => {
                return ModuleValueLookup::Ambiguous;
            }
        };
        record_qualified_module_value_selection_work();
        let Some(index) = self.visible_module_value_index_for_use(
            use_decl,
            name,
            current_module,
            current_package,
        ) else {
            return ModuleValueLookup::Missing;
        };
        self.module_value_at_index(index)
    }

    fn visible_module_value_index_for_use(
        &self,
        use_decl: &UseDecl,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueIndex> {
        let identity = (
            use_decl.resolved_target().package,
            Some(use_decl.name.clone()),
            name.to_owned(),
        );
        let index = *self.module_values_by_identity.get(&identity)?;
        let private_access = self.companion_private_module_value_access_allowed(
            use_decl,
            current_module,
            current_package,
        );
        record_qualified_module_value_visibility_work();
        let available = match index {
            ModuleValueIndex::Unique(index) => self.module_values[index].available,
            ModuleValueIndex::Collision => false,
        };
        let visible = available
            && (self.public_module_value_identities.contains(&identity) || private_access);
        visible.then_some(index)
    }

    fn module_value_at_index(&self, index: ModuleValueIndex) -> ModuleValueLookup<'_> {
        match index {
            ModuleValueIndex::Unique(index) => {
                let value = &self.module_values[index];
                if value.available {
                    ModuleValueLookup::Available(value)
                } else {
                    ModuleValueLookup::Unavailable
                }
            }
            ModuleValueIndex::Collision => ModuleValueLookup::Unavailable,
        }
    }

    fn companion_private_module_value_access_allowed(
        &self,
        use_decl: &UseDecl,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> bool {
        let current_owner = ResolvedImportOwner {
            package: current_package.map(str::to_owned),
            module: current_module.map(str::to_owned),
        };
        let resolved_target = use_decl.resolved_target();
        let imported_target = ResolvedImportOwner {
            package: resolved_target.package,
            module: Some(resolved_target.module),
        };
        self.companion_module_value_access_targets
            .get(&current_owner)
            .is_some_and(|allowed_target| allowed_target == &imported_target)
    }

    pub(crate) fn resolves_available_module_value_alias_target(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> bool {
        matches!(
            self.module_value_path_in_owner(segments, current_module, current_package),
            ModuleValueLookup::Available(_)
        )
    }

    pub(crate) fn same_module_value_path_matches_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> bool {
        let Some((_, qualifier)) = segments.split_last() else {
            return false;
        };
        if qualifier.is_empty() {
            return true;
        }
        let Some(module) = current_module else {
            return false;
        };
        let qualifier = qualifier.join("::");
        record_qualified_module_value_same_owner_work();
        let key = (
            veln_ast::ResolvedImportOwner {
                package: current_package.map(str::to_string),
                module: current_module.map(str::to_string),
            },
            qualifier.clone(),
        );
        if self.blocked_exact_module_value_imports.contains(&key)
            || self.exact_module_value_imports.contains(&key)
        {
            return false;
        }
        qualifier == module
            || (!qualifier.contains("::") && module.rsplit("::").next() == Some(qualifier.as_str()))
    }

    pub(crate) fn invalid_cased_path_segment<'a>(
        &'a self,
        segments: &[String],
        segment_spans: &[SourceSpan],
        enclosing_function_span: &SourceSpan,
    ) -> Option<&'a InvalidName> {
        self.invalid_names.iter().find(|invalid| {
            invalid.occurrence == NameOccurrence::PathSegment
                && invalid
                    .enclosing_function_span
                    .as_ref()
                    .is_some_and(|span| {
                        span.file == enclosing_function_span.file
                            && span.start.offset == enclosing_function_span.start.offset
                            && span.end.offset == enclosing_function_span.end.offset
                    })
                && invalid
                    .segment_index
                    .is_some_and(|index| index < segments.len() && index < segment_spans.len())
                && invalid.segment_index.is_some_and(|index| {
                    invalid.name == segments[index]
                        && invalid.span.file == segment_spans[index].file
                        && invalid.span.start.offset == segment_spans[index].start.offset
                        && invalid.span.end.offset == segment_spans[index].end.offset
                })
        })
    }

    fn functions_named(&self, name: &str) -> impl Iterator<Item = &FunctionSignature> {
        self.functions_by_name
            .get(name)
            .into_iter()
            .flatten()
            .map(|index| &self.functions[*index])
    }

    pub(crate) fn from_module(module: &SurfaceModule) -> Self {
        Self::from_module_with_base(module, None)
    }

    // Path roles depend on declaration identity, visibility, and arity, not inferred
    // parameter/return types or effects. Do not use this environment for typechecking.
    pub(crate) fn for_path_classification(module: &SurfaceModule) -> Self {
        facts::from_module_for_path_classification(module)
    }

    #[cfg(test)]
    pub(crate) fn from_module_with_base_for_test(
        module: &SurfaceModule,
        base: &TypeEnvironment,
    ) -> Self {
        Self::from_module_with_base(module, Some(base))
    }

    pub(crate) fn from_module_with_standard(
        module: &SurfaceModule,
        standard: &ReusableStandardEnvironment,
    ) -> Self {
        if standard.identity != standard_semantic_identity() {
            return Self::from_module(module);
        }
        let application_module = module_without_reusable_standard_declarations(module, standard);
        let standard_module_names = reusable_standard_module_names_for(module);
        let standard_environment = standard.environment_for_modules(&standard_module_names);
        if application_module_is_empty(&application_module) {
            return standard_environment.as_ref().clone();
        }
        #[cfg(test)]
        standard_reuse_counters::record_application_prepare();
        Self::from_module_with_base(&application_module, Some(standard_environment.as_ref()))
    }

    pub(crate) fn from_application_module_with_standard(
        application_module: &SurfaceModule,
        selected_standard_module: &SurfaceModule,
        standard: &ReusableStandardEnvironment,
    ) -> Self {
        let standard_module_names = module_standard_names(selected_standard_module);
        Self::from_application_module_with_standard_module_names(
            application_module,
            &standard_module_names,
            standard,
        )
    }

    pub(crate) fn from_application_module_with_standard_module_names(
        application_module: &SurfaceModule,
        standard_module_names: &BTreeSet<String>,
        standard: &ReusableStandardEnvironment,
    ) -> Self {
        if standard.identity != standard_semantic_identity() {
            return Self::from_module(application_module);
        }
        let application_module =
            module_without_reusable_standard_declarations(application_module, standard);
        let standard_environment = standard.environment_for_modules(standard_module_names);
        if application_module_is_empty(&application_module) {
            return standard_environment.as_ref().clone();
        }
        #[cfg(test)]
        standard_reuse_counters::record_application_prepare();
        Self::from_module_with_base(&application_module, Some(standard_environment.as_ref()))
    }

    #[cfg(test)]
    pub(crate) fn standard_function_modules_for_test(&self) -> BTreeSet<String> {
        self.functions
            .iter()
            .filter_map(|function| function.module_name.clone())
            .filter(|module| is_standard_module_name(Some(module.as_str())))
            .collect()
    }

    fn from_module_with_base(module: &SurfaceModule, base: Option<&TypeEnvironment>) -> Self {
        facts::from_module_with_base(module, base)
    }

    pub(crate) fn function(&self, name: &str) -> Option<&FunctionSignature> {
        self.functions_named(name).next()
    }

    pub(crate) fn function_type_parameter(
        &self,
        identity: &str,
    ) -> Option<(
        &FunctionSignature,
        &crate::types::signatures::FunctionTypeParameter,
    )> {
        #[cfg(test)]
        FUNCTION_TYPE_PARAMETER_PROVENANCE_WORK.update(|(entries, probes)| (entries, probes + 1));
        let (function_index, parameter_index) =
            *self.function_type_parameters_by_identity.get(identity)?;
        let function = self.functions.get(function_index)?;
        let parameter = function.type_parameters.get(parameter_index)?;
        (parameter.identity == identity).then_some((function, parameter))
    }

    #[cfg(test)]
    pub(crate) fn function_is_published_for_test(&self, name: &str) -> bool {
        self.functions_named(name).any(|function| {
            !self
                .unpublished_functions
                .contains(&function_publication_key(function))
        })
    }

    pub(in crate::types) fn published_functions(&self) -> impl Iterator<Item = &FunctionSignature> {
        self.functions.iter().filter(|function| {
            !self
                .unpublished_functions
                .contains(&function_publication_key(function))
        })
    }

    pub(crate) fn function_is_published(&self, function: &Function) -> bool {
        !self
            .unpublished_functions
            .contains(&source_function_publication_key(function))
    }

    #[cfg(test)]
    pub(crate) fn local_function_value_recovery(
        &self,
        name: &str,
        current_module: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.local_function_value_recovery_in_owner(name, current_module, None)
    }

    pub(crate) fn local_function_value_recovery_in_owner(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        if self.local_value_recovery_candidate_count_in_owner(name, current_module, current_package)
            != 1
        {
            return None;
        }
        let mut matches = self
            .function_recovery_signatures
            .iter()
            .filter(|signature| {
                signature.module_name.as_deref() == current_module
                    && signature.package_name.as_deref() == current_package
                    && signature.name == name
            });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    pub(crate) fn local_value_recovery_candidate_count_in_owner(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> usize {
        self.local_function_value_recovery_count(name, current_module, current_package)
            + self.local_constructor_recovery_count(name, current_module, current_package, None)
    }

    fn local_function_value_recovery_count(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> usize {
        self.function_recovery_signatures
            .iter()
            .filter(|signature| {
                signature.module_name.as_deref() == current_module
                    && signature.package_name.as_deref() == current_package
                    && signature.name == name
            })
            .count()
    }

    #[cfg(test)]
    pub(crate) fn local_call_recovery_candidate_count(
        &self,
        name: &str,
        current_module: Option<&str>,
        arg_count: usize,
    ) -> usize {
        self.local_call_recovery_candidate_count_in_owner(name, current_module, None, arg_count)
    }

    pub(crate) fn local_call_recovery_candidate_count_in_owner(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
        arg_count: usize,
    ) -> usize {
        self.local_function_call_recovery_count(name, current_module, current_package, arg_count)
            + self.local_constructor_recovery_count(
                name,
                current_module,
                current_package,
                Some(arg_count),
            )
    }

    fn local_function_call_recovery_count(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
        arg_count: usize,
    ) -> usize {
        self.function_recoveries
            .iter()
            .filter(|(key, _)| {
                key.module_name.as_deref() == current_module
                    && key.package_name.as_deref() == current_package
                    && key.name.as_str() == name
                    && key.accepts_arg_count(arg_count)
            })
            .map(|(_, count)| *count)
            .sum::<usize>()
    }

    fn local_constructor_recovery_count(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
        arg_count: Option<usize>,
    ) -> usize {
        self.constructor_recoveries
            .iter()
            .filter(|(key, _)| {
                key.module_name.as_deref() == current_module
                    && key.package_name.as_deref() == current_package
                    && key.name.as_str() == name
                    && arg_count.is_none_or(|count| key.field_count == count)
            })
            .map(|(_, count)| *count)
            .sum::<usize>()
    }

    pub(crate) fn function_for(&self, source: &Function) -> Option<&FunctionSignature> {
        let name = source.name.as_deref()?;
        self.functions_named(name).find(|function| {
            function.node_id == source.node_id
                && function.name == name
                && function.module_name == source.module_name
                && function.package_name == source.package_name
                && function.span == source.span
        })
    }

    #[cfg(test)]
    pub(crate) fn unqualified_function(
        &self,
        name: &str,
        current_module: Option<&str>,
    ) -> FunctionLookup<'_> {
        self.unqualified_function_in_owner(name, current_module, None)
    }

    pub(crate) fn unqualified_function_in_owner(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> FunctionLookup<'_> {
        if let Some(function) = self.functions_named(name).find(|function| {
            function.name == name
                && function.module_name.as_deref() == current_module
                && function.package_name.as_deref() == current_package
        }) {
            return FunctionLookup::Found(function);
        }

        let mut matches = self.functions_named(name).filter(|function| {
            self.function_is_unqualified_import(function, name, current_module, current_package)
        });
        let Some(first) = matches.next() else {
            return FunctionLookup::Missing;
        };
        if matches.next().is_some() {
            FunctionLookup::Ambiguous
        } else {
            FunctionLookup::Found(first)
        }
    }

    pub(crate) fn unqualified_function_import_candidates(
        &self,
        name: &str,
        current_module: Option<&str>,
    ) -> Vec<&FunctionSignature> {
        self.functions_named(name)
            .filter(|function| {
                self.function_is_unqualified_import(function, name, current_module, None)
            })
            .collect()
    }

    fn function_is_unqualified_import(
        &self,
        function: &FunctionSignature,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> bool {
        function.name == name
            && function.visibility == Visibility::Public
            && function.module_name.as_deref().is_some_and(|module_name| {
                self.uses.iter().any(|use_decl| {
                    crate::name_recovery::use_decl_contributes_bare_exports(use_decl)
                        && use_decl.module_name.as_deref() == current_module
                        && current_package.is_none_or(|package| {
                            use_decl.importing_package.as_deref() == Some(package)
                        })
                        && use_decl.name.as_str() == module_name
                        && function.package_name == use_decl.resolved_target().package
                })
            })
    }

    pub(crate) fn function_path(
        &self,
        segments: &[String],
        current_module: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.function_path_with_inferred_owner(segments, current_module, true)
    }

    pub(crate) fn function_path_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.function_path_with_companion_access(segments, current_module, current_package, true)
    }

    pub(crate) fn function_path_for_value(
        &self,
        segments: &[String],
        current_module: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.function_path_with_inferred_owner(segments, current_module, false)
    }

    pub(crate) fn function_path_for_value_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.function_path_with_companion_access(segments, current_module, current_package, false)
    }

    fn function_path_with_inferred_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        allow_companion_private_access: bool,
    ) -> Option<&FunctionSignature> {
        match segments {
            [name] => self.function(name),
            [_, .., name] => {
                let use_decl = imported_use_for_path(
                    &self.uses,
                    &segments[..segments.len() - 1],
                    current_module,
                )?;
                let module_name = use_decl.name.as_str();
                self.functions_named(name).find(|function| {
                    function.module_name.as_deref() == Some(module_name)
                        && self.imported_function_is_visible(
                            function,
                            use_decl,
                            current_module,
                            allow_companion_private_access,
                        )
                })
            }
            _ => None,
        }
    }

    fn function_path_with_companion_access(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
        allow_companion_private_access: bool,
    ) -> Option<&FunctionSignature> {
        match segments {
            [name] => self
                .unqualified_function_in_owner(name, current_module, current_package)
                .found(),
            [_, .., name] => {
                let use_decl = imported_use_for_path_in_owner(
                    &self.uses,
                    &segments[..segments.len() - 1],
                    current_module,
                    current_package,
                )?;
                let module_name = use_decl.name.as_str();
                self.functions_named(name).find(|function| {
                    function.module_name.as_deref() == Some(module_name)
                        && self.imported_function_is_visible(
                            function,
                            use_decl,
                            current_module,
                            allow_companion_private_access,
                        )
                })
            }
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn schema_decode_step_signature(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.schema_decode_step_signature_in_owner(schema_path, current_module, None)
    }

    pub(crate) fn schema_decode_step_signature_in_owner(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.schema_helper_signature(
            schema_path,
            current_module,
            current_package,
            schema_decode_step_function_name,
        )
    }

    pub(crate) fn schema_encode_signature_in_owner(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.schema_helper_signature(
            schema_path,
            current_module,
            current_package,
            schema_encode_function_name,
        )
    }

    pub(crate) fn schema_runtime_validation_signature_in_owner(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&FunctionSignature> {
        self.schema_helper_signature(
            schema_path,
            current_module,
            current_package,
            schema_runtime_validation_function_name,
        )
    }

    fn schema_helper_signature(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
        helper_name_for: fn(&str) -> String,
    ) -> Option<&FunctionSignature> {
        let schema = self.schema_symbols.schema_target_path(
            schema_path,
            current_module,
            current_package,
            &self.uses,
            true,
            &self.companion_schema_access_targets,
            &mut Vec::new(),
        )?;
        let helper_name = helper_name_for(&schema.name);
        self.functions_named(&helper_name).find(|function| {
            function.module_name == schema.module_name
                && function.package_name == schema.package_name
                && self.schema_helper_is_visible(
                    function.visibility,
                    schema.module_name.as_deref(),
                    current_module,
                )
        })
    }

    pub(crate) fn unsupported_schema_encode_field(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<UnsupportedSchemaEncodeField> {
        let schema = self.schema_symbols.schema_target_path(
            schema_path,
            current_module,
            current_package,
            &self.uses,
            true,
            &self.companion_schema_access_targets,
            &mut Vec::new(),
        )?;
        let field = schema.unsupported_format_neutral_encode_field.clone()?;
        Some(UnsupportedSchemaEncodeField {
            schema_name: schema.name.clone(),
            schema_span: schema.span.clone(),
            field,
        })
    }

    #[cfg(test)]
    pub(crate) fn schema_reference_error(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
    ) -> SchemaReferenceError {
        self.schema_reference_error_in_owner(schema_path, current_module, None)
    }

    pub(crate) fn schema_reference_error_in_owner(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> SchemaReferenceError {
        if self.schema_symbols.schema_path_is_ambiguous(
            schema_path,
            current_module,
            current_package,
        ) {
            return SchemaReferenceError {
                kind: SchemaReferenceErrorKind::Ambiguous,
                resolved_kind: None,
            };
        }
        let wrong_kind =
            self.wrong_schema_reference_kind(schema_path, current_module, current_package);
        let visible_schema = self
            .schema_symbols
            .schema_target_path(
                schema_path,
                current_module,
                current_package,
                &self.uses,
                true,
                &self.companion_schema_access_targets,
                &mut Vec::new(),
            )
            .is_some();
        if visible_schema {
            return SchemaReferenceError {
                kind: SchemaReferenceErrorKind::Unresolved,
                resolved_kind: None,
            };
        }
        if self.schema_symbols.private_schema(
            schema_path,
            current_module,
            current_package,
            &self.uses,
            &self.companion_schema_access_targets,
        ) {
            return SchemaReferenceError {
                kind: SchemaReferenceErrorKind::Private,
                resolved_kind: Some("schema"),
            };
        }
        if let Some(alias_target) = self.schema_symbols.schema_alias_target(
            schema_path,
            current_module,
            current_package,
            &self.uses,
        ) && let Some(kind) = self.wrong_schema_reference_kind(
            &alias_target.target,
            alias_target.module_name.as_deref(),
            alias_target.package_name.as_deref(),
        ) {
            return SchemaReferenceError {
                kind: SchemaReferenceErrorKind::WrongKind,
                resolved_kind: Some(kind),
            };
        }
        if let Some(kind) = wrong_kind {
            return SchemaReferenceError {
                kind: SchemaReferenceErrorKind::WrongKind,
                resolved_kind: Some(kind),
            };
        }
        SchemaReferenceError {
            kind: SchemaReferenceErrorKind::Unresolved,
            resolved_kind: None,
        }
    }

    pub(crate) fn companion_schema_access_target(
        &self,
        current_module: Option<&str>,
    ) -> Option<&str> {
        let current_module = current_module?;
        self.companion_schema_access_targets
            .get(current_module)
            .map(String::as_str)
    }

    fn wrong_schema_reference_kind(
        &self,
        schema_path: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&'static str> {
        let (name, module_name, package_name) =
            self.resolve_symbol_module(schema_path, current_module, current_package)?;
        if self.type_symbols.iter().any(|symbol| {
            symbol.name == name.as_str()
                && symbol.module_name.as_deref() == module_name.as_deref()
                && symbol.package_name == package_name
                && self.symbol_is_visible(symbol, module_name.as_deref(), current_module)
        }) {
            return Some("type");
        }
        if self.functions_named(&name).any(|function| {
            function.module_name.as_deref() == module_name.as_deref()
                && function.package_name == package_name
                && self.symbol_is_visible(function, module_name.as_deref(), current_module)
        }) {
            return Some("function");
        }
        None
    }

    fn resolve_symbol_module(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<(String, Option<String>, Option<String>)> {
        match segments {
            [name] => Some((
                name.clone(),
                current_module.map(str::to_string),
                current_package.map(str::to_string),
            )),
            [_, .., name] => {
                let use_decl = imported_use_for_path_in_owner(
                    &self.uses,
                    &segments[..segments.len() - 1],
                    current_module,
                    current_package,
                )?;
                Some((
                    name.clone(),
                    Some(use_decl.name.clone()),
                    use_decl.resolved_target().package,
                ))
            }
            _ => None,
        }
    }

    fn symbol_is_visible(
        &self,
        symbol: &impl SymbolVisibility,
        module_name: Option<&str>,
        current_module: Option<&str>,
    ) -> bool {
        module_name == current_module || symbol.visibility() == Visibility::Public
    }

    fn schema_helper_is_visible(
        &self,
        visibility: Visibility,
        schema_module: Option<&str>,
        current_module: Option<&str>,
    ) -> bool {
        schema_module == current_module
            || visibility == Visibility::Public
            || current_module.is_some_and(|current_module| {
                schema_module.is_some_and(|schema_module| {
                    self.companion_schema_access_targets
                        .get(current_module)
                        .is_some_and(|allowed_target| allowed_target == schema_module)
                })
            })
    }

    fn imported_function_is_visible(
        &self,
        function: &FunctionSignature,
        use_decl: &UseDecl,
        current_module: Option<&str>,
        allow_companion_private_access: bool,
    ) -> bool {
        if function.package_name != use_decl.resolved_target().package {
            return false;
        }
        if function.visibility == Visibility::Public {
            return true;
        }
        if use_decl.package.is_some() {
            return false;
        }
        if use_decl.importing_package.as_deref() == Some(veln_stdlib::PACKAGE_NAME)
            && function
                .module_name
                .as_deref()
                .is_some_and(|module| module.starts_with("std::"))
        {
            return true;
        }
        if !allow_companion_private_access {
            return false;
        }
        current_module.is_some_and(|current_module| {
            function.module_name.as_ref().is_some_and(|target_module| {
                self.companion_function_access_targets
                    .get(current_module)
                    .is_some_and(|allowed_target| allowed_target == target_module)
            })
        })
    }
}

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct FunctionRecoveryKey {
    package_name: Option<String>,
    module_name: Option<String>,
    name: String,
    fixed_arg_count: usize,
    has_variadic: bool,
}

impl FunctionRecoveryKey {
    fn accepts_arg_count(&self, arg_count: usize) -> bool {
        if self.has_variadic {
            arg_count >= self.fixed_arg_count
        } else {
            arg_count == self.fixed_arg_count
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ConstructorRecoveryKey {
    package_name: Option<String>,
    module_name: Option<String>,
    name: String,
    field_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ImportConstructorRecoveryKey {
    current_package: Option<String>,
    current_module: Option<String>,
    target_package: Option<String>,
    target_module: String,
    alias: String,
    constructor_segments: Vec<String>,
    field_count: usize,
}
