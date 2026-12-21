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

mod cyclic_admission;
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
mod annotation_validation;
mod quarantined_imports;
mod refinement_case_recovery;
mod refinements;
mod standard_subset;

#[derive(Clone)]
pub(crate) struct TypeEnvironment {
    explicit_calls: Arc<crate::types::call_query_facts::ExplicitCallTypes>,
    numeric_shape_types: Arc<std::sync::OnceLock<numeric_shapes::NumericShapeTypes>>,
    pub(crate) local_annotation_acceptance: Arc<LocalAnnotationAcceptance>,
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
    explicit_generic_declarations: HashMap<FunctionPublicationKey, Option<veln_ast::EffectBinder>>,
    omitted_private_parameters: HashMap<(veln_source::SourcePath, usize), Vec<bool>>,
    recursive_groups: HashMap<FunctionPublicationKey, usize>,
    functions: FunctionSignatureFacts,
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
    pub(crate) fn omitted_private_parameters(&self, declaration: &SourceSpan) -> Option<&[bool]> {
        self.omitted_private_parameters
            .get(&(declaration.file.clone(), declaration.start.offset))
            .map(Vec::as_slice)
    }

    pub(crate) fn ir_known_symbols(&self) -> veln_ir::KnownSymbols {
        let mut symbols = veln_ir::KnownSymbols::default();
        for function in self.functions.iter() {
            symbols.insert_function(
                function.target_name.clone(),
                // Source variadics are packed into one retained List operand.
                function.params.len()
                    + usize::from(function.variadic.is_some())
                    + usize::from(function.callsite),
                false,
            );
        }
        // Partial module IR can refer to providers emitted only when linking
        // the selected standard bodies. Their identities come from declarations.
        let operation_arities: HashMap<_, HashMap<_, _>> = self
            .effects
            .iter()
            .map(|effect| {
                (
                    effect.qualified_name.as_str(),
                    effect
                        .operations
                        .iter()
                        .map(|operation| (operation.name.as_str(), operation.params.len()))
                        .collect(),
                )
            })
            .collect();
        for handler in &self.handlers {
            for clause in &handler.operation_clauses {
                if let Some(arity) = operation_arities
                    .get(handler.effect.as_str())
                    .and_then(|operations| operations.get(clause.operation.as_str()))
                {
                    symbols.insert_function(
                        clause.target_name.clone(),
                        handler.params.len() + arity,
                        false,
                    );
                }
            }
        }
        for value in &self.module_values {
            let (package, module, name) = value.identity();
            symbols.insert_module_value(veln_core::CoreModuleValueIdentity {
                package,
                module,
                name,
            });
        }
        symbols
    }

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

mod function_resolution;
mod module_values;
mod schema_resolution;
mod type_parameters;
pub(crate) use type_parameters::TypeParameterIdentityContext;
use type_parameters::function_type_parameter_provenance_index;
#[cfg(test)]
pub(crate) use type_parameters::{
    reset_function_type_parameter_provenance_work, reset_type_parameter_context_work,
    take_function_type_parameter_provenance_work, take_type_parameter_context_work,
};

mod expression_results;
mod numeric_shapes;
