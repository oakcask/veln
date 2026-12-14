//! Shared project analysis for Veln tools.

mod analysis;
mod diagnostics;
mod surface;

pub use analysis::{
    AnalysisTiming, DoctestMode, ProjectAnalysis, ReachableEntryAnalysis, analyze_project,
    analyze_project_with_captured_dependencies, analyze_project_with_captured_dependency_index,
    analyze_project_with_timings, checked_project_diagnostics,
    checked_project_diagnostics_with_captured_dependencies,
    is_generic_or_function_variance_failure,
};
pub use diagnostics::parse_diagnostic_to_envelope;
pub use surface::{
    CapturedDependencyIndex, CapturedDependencyProject, CapturedDependencyResolutionWork,
    derive_export_source_module_path, derive_source_module_path,
    invalid_case_rejected_visible_module_path, is_source_path_invalid_case_diagnostic,
    load_surface_module, project_source_package, validate_manifest_dependencies,
    validate_manifest_exports,
};

#[cfg(test)]
mod tests;
