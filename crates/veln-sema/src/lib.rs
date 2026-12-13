//! Name, type, effect, contract, and hole analysis.

mod adt;
mod adt_source_less;
mod aggregate_type_join;
mod analysis;
mod builtin_type_syntax;
mod call_resolution;
mod contracts;
mod diagnostics;
mod effect_rows;
mod effects;
mod graph;
mod inference_work;
mod lowering;
mod name_recovery;
mod navigation;
mod operator_rules;
mod pipeline;
mod predicate_text;
mod prelude;
mod repair_candidates;
mod schema;
mod semantic_model;
mod source_less_lookup;
mod source_less_names;
mod standard_names;
mod standard_symbols;
#[cfg(test)]
mod tests;
mod type_annotation_parser;
mod type_lowering;
mod type_relations;
mod type_syntax;
mod types;
#[cfg(feature = "typing-oracle")]
#[doc(hidden)]
pub mod typing_oracle;
mod variant_refinement_rendering;

#[cfg(test)]
pub(crate) use analysis::{
    reset_module_value_annotation_dedup_work, reset_module_value_availability_work,
    take_module_value_annotation_dedup_work, take_module_value_availability_work,
};
pub use name_recovery::normal_imported_module_for_path;
pub use navigation::{
    ImportNamespaceParticipant, ModuleValueNavigationIdentity, ResolvedExplicitImportAlias,
    ResolvedImportPathIndex, ResolvedImportPathPrefix, ResolvedImportPathPrefixSelection,
    ResolvedModuleValueNavigation, ResolvedNavigationImport, ResolvedNavigationImportIdentity,
    ResolvedSchemaAlias, ResolvedSchemaCompositionReference, import_namespace_participants,
    resolved_explicit_import_aliases, resolved_module_value_navigation,
    resolved_navigation_imports, resolved_schema_alias_chains, resolved_schema_aliases,
    resolved_schema_composition_references, schema_repeat_count_expression_is_valid,
};
#[cfg(test)]
pub(crate) use navigation::{
    reset_schema_alias_chain_resolution_work, reset_schema_alias_target_import_work,
    schema_alias_chain_resolution_work, schema_alias_target_import_work,
};
pub use pipeline::{
    CanonicalTypeAnnotationIdentity, CanonicalTypeAnnotationWork, LoweredSurfaceModule,
    ModuleValuePublicationDiagnostic, ModuleValuePublicationIdentity, ModuleValuePublicationWork,
    PublicationDiagnosticCause, UnpublishedDeclaration, VariantRefinementClassificationWork,
    analyze_surface_module, canonical_type_annotation_identities_with_context,
    canonical_type_annotation_identities_with_context_and_work, check_project_surface_module,
    check_project_surface_module_with_standard_environment,
    check_project_surface_module_with_standard_modules_environment,
    classified_project_qualified_path_segments,
    classified_project_qualified_path_segments_with_context,
    classified_project_qualified_path_segments_with_context_and_work, lower_checked_surface_module,
    lower_project_reachable_surface_module,
    lower_project_reachable_surface_module_with_standard_environment,
    lower_project_reachable_surface_modules_with_standard_environment_and_target,
    prepare_current_reusable_standard_surface_module_environment,
    prepare_reusable_standard_surface_module_environment,
    try_prepare_current_reusable_standard_surface_module_environment,
    validate_standard_symbol_registry_diagnostic,
};
#[cfg(test)]
pub(crate) use pipeline::{
    analyze_surface_module_with_base_for_test, check_project_surface_module_with_base_for_test,
    publication_propagation_work, reset_publication_propagation_work,
};
pub use type_syntax::{type_annotation_reference_names, type_annotation_reference_paths};
pub use types::ReusableStandardEnvironment;
#[cfg(test)]
pub use types::standard_reuse_counters;
