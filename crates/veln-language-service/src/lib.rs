//! Editor- and transport-neutral definition and reference services for Veln.

mod navigation;
mod package_documentation;
mod presentation;
mod uri_encoding;
mod virtual_source;

use uri_encoding::encoded_uri_segment;

pub use navigation::{
    NavigationLocation, NavigationResult, NavigationSource, PackageOrigin, RenameAffectedScope,
    RenameFailure, RenameFailureKind, RenameNameClass, RenameRequiredInitial, SelectedSymbol,
    SourcePosition, SymbolDeclarationKind, SymbolKind, definition_at, navigate,
    navigate_for_rename, navigation_result_for_rename, validate_rename,
    validate_rename_in_snapshot,
};
pub use package_documentation::{
    PACKAGE_DOCUMENTATION_MARKDOWN_MEDIA_TYPE, PackageDocAlias, PackageDocCatalog,
    PackageDocDeclaration, PackageDocDeclarationLocation, PackageDocDependencySnapshots,
    PackageDocDiagnostic, PackageDocDiagnosticSpan, PackageDocDoctest, PackageDocExpectedOutput,
    PackageDocFunctionContract, PackageDocGeneration, PackageDocGenerationStatus,
    PackageDocGeneratorContract, PackageDocMetadata, PackageDocModule, PackageDocReference,
    PackageDocResult, PackageDocResultKind, PackageDocSearchCandidate, PackageDocTypeConstructor,
    RenderedPackageDocResource, render_package_documentation,
};
pub use presentation::{
    CompletionCandidate, CompletionCandidateKind, ImportAliasPresentation,
    ImportAliasPresentationSelection, ImportAliasProvenance, SignatureHelp, completion_at,
    import_alias_presentation_at, signature_help_at,
};
pub use virtual_source::{VirtualSourceCatalog, VirtualSourceCatalogError, VirtualSourceEntry};

use std::collections::{BTreeSet, HashSet};
use std::error::Error;
use std::fmt;
use std::sync::{Arc, OnceLock};

use navigation::{IndexedDependencies, ModuleValueNavigationCache, SymbolIndex};
use veln_analysis::derive_export_source_module_path;
use veln_project::{
    CapturedPackageSnapshot, CapturedPackageSource, PackageIdentity, ProjectManifest,
};
use veln_source::{SourceFile, SourcePath};

#[derive(Clone, Debug)]
pub struct EffectiveProjectSnapshot {
    sources: Vec<SourceFile>,
    direct_dependencies: Vec<DirectDependencySnapshot>,
    standard_library: Option<DirectDependencySnapshot>,
    indexed_direct_dependencies: Arc<OnceLock<Arc<IndexedDependencies>>>,
    indexed_standard_library: Arc<OnceLock<Arc<IndexedDependencies>>>,
    direct_dependency_schema_navigation_index: OnceLock<Arc<SymbolIndex>>,
    schema_navigation_index: OnceLock<Arc<SymbolIndex>>,
    navigation_index: OnceLock<Arc<SymbolIndex>>,
    module_value_navigation: Arc<ModuleValueNavigationCache>,
    signature_function_names: OnceLock<Arc<HashSet<String>>>,
}

impl EffectiveProjectSnapshot {
    pub fn new(sources: Vec<SourceFile>) -> Self {
        Self {
            sources,
            direct_dependencies: Vec::new(),
            standard_library: None,
            indexed_direct_dependencies: Arc::new(OnceLock::new()),
            indexed_standard_library: Arc::new(OnceLock::new()),
            direct_dependency_schema_navigation_index: OnceLock::new(),
            schema_navigation_index: OnceLock::new(),
            navigation_index: OnceLock::new(),
            module_value_navigation: Arc::default(),
            signature_function_names: OnceLock::new(),
        }
    }

    pub fn with_direct_dependencies(
        sources: Vec<SourceFile>,
        direct_dependencies: Vec<DirectDependencySnapshot>,
    ) -> Self {
        Self {
            sources,
            direct_dependencies,
            standard_library: None,
            indexed_direct_dependencies: Arc::new(OnceLock::new()),
            indexed_standard_library: Arc::new(OnceLock::new()),
            direct_dependency_schema_navigation_index: OnceLock::new(),
            schema_navigation_index: OnceLock::new(),
            navigation_index: OnceLock::new(),
            module_value_navigation: Arc::default(),
            signature_function_names: OnceLock::new(),
        }
    }

    pub fn with_standard_library(mut self, standard_library: DirectDependencySnapshot) -> Self {
        self.indexed_standard_library = Arc::clone(&standard_library.indexed_navigation);
        self.standard_library = Some(standard_library);
        self.navigation_index = OnceLock::new();
        self.schema_navigation_index = OnceLock::new();
        self.module_value_navigation = Arc::default();
        self.signature_function_names = OnceLock::new();
        self
    }

    pub fn with_direct_dependency_layer(
        &self,
        direct_dependencies: Vec<DirectDependencySnapshot>,
    ) -> Self {
        Self {
            sources: self.sources.clone(),
            direct_dependencies,
            standard_library: self.standard_library.clone(),
            indexed_direct_dependencies: Arc::new(OnceLock::new()),
            indexed_standard_library: Arc::clone(&self.indexed_standard_library),
            direct_dependency_schema_navigation_index: OnceLock::new(),
            schema_navigation_index: OnceLock::new(),
            navigation_index: OnceLock::new(),
            module_value_navigation: Arc::default(),
            signature_function_names: OnceLock::new(),
        }
    }

    pub fn with_workspace_layer(&self, sources: Vec<SourceFile>) -> Self {
        Self {
            sources,
            direct_dependencies: self.direct_dependencies.clone(),
            standard_library: self.standard_library.clone(),
            indexed_direct_dependencies: Arc::clone(&self.indexed_direct_dependencies),
            indexed_standard_library: Arc::clone(&self.indexed_standard_library),
            direct_dependency_schema_navigation_index: OnceLock::new(),
            schema_navigation_index: OnceLock::new(),
            navigation_index: OnceLock::new(),
            module_value_navigation: Arc::default(),
            signature_function_names: OnceLock::new(),
        }
    }

    pub fn has_workspace_layer(&self, sources: &[SourceFile]) -> bool {
        self.sources.len() == sources.len()
            && self
                .sources
                .iter()
                .zip(sources)
                .all(|(retained, captured)| {
                    retained.path() == captured.path()
                        && retained.text() == captured.text()
                        && retained.generated_origin() == captured.generated_origin()
                })
    }

    pub fn has_direct_dependency_layer(
        &self,
        direct_dependencies: &[DirectDependencySnapshot],
    ) -> bool {
        self.direct_dependencies.len() == direct_dependencies.len()
            && self
                .direct_dependencies
                .iter()
                .zip(direct_dependencies)
                .all(|(retained, captured)| retained.matches_capture(captured))
    }

    pub fn with_workspace_overlays(&self, overlays: impl IntoIterator<Item = SourceFile>) -> Self {
        let mut sources = self.sources.clone();
        for overlay in overlays {
            let source_path = overlay.path().as_str().to_string();
            if let Some(existing) = sources
                .iter_mut()
                .find(|source| source.path().as_str() == source_path)
            {
                *existing = overlay;
            } else {
                sources.push(overlay);
            }
        }
        sources.sort_by(|left, right| left.path().as_str().cmp(right.path().as_str()));
        Self {
            sources,
            direct_dependencies: self.direct_dependencies.clone(),
            standard_library: self.standard_library.clone(),
            indexed_direct_dependencies: Arc::clone(&self.indexed_direct_dependencies),
            indexed_standard_library: Arc::clone(&self.indexed_standard_library),
            direct_dependency_schema_navigation_index: OnceLock::new(),
            schema_navigation_index: OnceLock::new(),
            navigation_index: OnceLock::new(),
            module_value_navigation: Arc::default(),
            signature_function_names: OnceLock::new(),
        }
    }

    fn direct_dependency_schema_navigation_index(&self) -> Arc<SymbolIndex> {
        self.direct_dependency_schema_navigation_index
            .get_or_init(|| {
                let direct_dependencies = self.indexed_direct_dependencies.get_or_init(|| {
                    Arc::new(IndexedDependencies::new_direct(
                        self.direct_dependencies.clone(),
                    ))
                });
                Arc::new(SymbolIndex::new_for_schema_navigation(
                    self.sources.clone(),
                    direct_dependencies,
                    &IndexedDependencies::empty(),
                ))
            })
            .clone()
    }

    fn schema_navigation_index(&self) -> Arc<SymbolIndex> {
        self.schema_navigation_index
            .get_or_init(|| {
                let direct_dependencies = self.indexed_direct_dependencies.get_or_init(|| {
                    Arc::new(IndexedDependencies::new_direct(
                        self.direct_dependencies.clone(),
                    ))
                });
                let standard_library = self.indexed_standard_library.get_or_init(|| {
                    Arc::new(IndexedDependencies::new_standard_library(
                        self.standard_library.clone(),
                    ))
                });
                Arc::new(SymbolIndex::new_with_path_classification(
                    self.sources.clone(),
                    direct_dependencies,
                    standard_library,
                    false,
                    &self.module_value_navigation,
                ))
            })
            .clone()
    }

    fn navigation_index_is_prepared(&self) -> bool {
        self.navigation_index.get().is_some()
    }

    fn navigation_index(&self) -> Arc<SymbolIndex> {
        self.navigation_index
            .get_or_init(|| {
                let direct_dependencies = self.indexed_direct_dependencies.get_or_init(|| {
                    Arc::new(IndexedDependencies::new_direct(
                        self.direct_dependencies.clone(),
                    ))
                });
                let standard_library = self.indexed_standard_library.get_or_init(|| {
                    Arc::new(IndexedDependencies::new_standard_library(
                        self.standard_library.clone(),
                    ))
                });
                Arc::new(SymbolIndex::new_with_path_classification(
                    self.sources.clone(),
                    direct_dependencies,
                    standard_library,
                    true,
                    &self.module_value_navigation,
                ))
            })
            .clone()
    }

    pub fn resolve_virtual_source(&self, uri: &str) -> Option<&[u8]> {
        self.direct_dependencies
            .iter()
            .find_map(|dependency| dependency.resolve_virtual_source(uri))
            .or_else(|| {
                self.standard_library
                    .as_ref()
                    .and_then(|standard_library| standard_library.resolve_virtual_source(uri))
            })
    }

    /// Lists canonical direct-dependency virtual-source URIs and retained bytes.
    pub fn direct_dependency_virtual_sources(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.direct_dependencies
            .iter()
            .flat_map(DirectDependencySnapshot::virtual_sources)
    }

    pub fn workspace_source(&self, path: &SourcePath) -> Option<&SourceFile> {
        self.sources.iter().find(|source| source.path() == path)
    }

    fn source_texts_for_signature_index(&self) -> impl Iterator<Item = &str> {
        self.sources
            .iter()
            .map(SourceFile::text)
            .chain(
                self.direct_dependencies
                    .iter()
                    .flat_map(|dependency| dependency.snapshot.sources())
                    .filter_map(|source| std::str::from_utf8(source.bytes()).ok()),
            )
            .chain(
                self.standard_library
                    .iter()
                    .flat_map(|dependency| dependency.snapshot.sources())
                    .filter_map(|source| std::str::from_utf8(source.bytes()).ok()),
            )
    }
}

#[derive(Clone, Debug)]
pub struct DirectDependencySnapshot {
    identity: PackageIdentity,
    snapshot: CapturedPackageSnapshot,
    exported_sources: BTreeSet<String>,
    virtual_sources: VirtualSourceCatalog,
    standard_library: bool,
    // The immutable package layer can be shared by independent project snapshots.
    indexed_navigation: Arc<OnceLock<Arc<IndexedDependencies>>>,
}

impl DirectDependencySnapshot {
    pub fn from_validated_manifest(
        expected_identity: &PackageIdentity,
        snapshot: CapturedPackageSnapshot,
        manifest: ProjectManifest,
    ) -> Result<Self, DirectDependencySnapshotError> {
        let actual_identity = manifest
            .package
            .fields
            .iter()
            .find(|field| field.key == "name")
            .ok_or(DirectDependencySnapshotError::MissingPackageName)?;
        if actual_identity.value != expected_identity.as_str() {
            return Err(DirectDependencySnapshotError::PackageNameMismatch {
                expected: expected_identity.as_str().to_string(),
                actual: actual_identity.value.clone(),
            });
        }
        let exported_sources = validated_exported_sources(&snapshot, manifest);
        let virtual_sources =
            VirtualSourceCatalog::new([(expected_identity.clone(), snapshot.clone())])?;
        Ok(Self {
            identity: expected_identity.clone(),
            snapshot,
            exported_sources,
            virtual_sources,
            standard_library: false,
            indexed_navigation: Arc::new(OnceLock::new()),
        })
    }

    pub fn from_validated_standard_library(
        snapshot: CapturedPackageSnapshot,
        manifest: ProjectManifest,
    ) -> Result<Self, DirectDependencySnapshotError> {
        let identity = PackageIdentity::embedded_standard();
        let mut standard_library = Self::from_validated_manifest(&identity, snapshot, manifest)?;
        standard_library.standard_library = true;
        Ok(standard_library)
    }

    fn indexed_sources(
        &self,
    ) -> impl Iterator<Item = (&CapturedPackageSource, &VirtualSourceEntry)> {
        self.snapshot
            .sources()
            .iter()
            .enumerate()
            .map(|(source_index, source)| {
                let entry = self
                    .virtual_sources
                    .entry_for_source(0, source_index)
                    .expect("direct dependency catalog contains every captured source");
                (source, entry)
            })
    }

    fn resolve_virtual_source(&self, uri: &str) -> Option<&[u8]> {
        self.virtual_sources.resolve(uri)
    }

    fn virtual_sources(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.virtual_sources.entries().map(|entry| {
            (
                entry.uri(),
                self.virtual_sources
                    .resolve(entry.uri())
                    .expect("direct dependency catalog resolves every listed source"),
            )
        })
    }

    fn matches_capture(&self, other: &Self) -> bool {
        self.identity == other.identity
            && self.snapshot == other.snapshot
            && self.exported_sources == other.exported_sources
            && self.standard_library == other.standard_library
    }
}

fn validated_exported_sources(
    snapshot: &CapturedPackageSnapshot,
    manifest: ProjectManifest,
) -> BTreeSet<String> {
    manifest
        .lib
        .exports
        .into_iter()
        .filter_map(|export| {
            let path = SourcePath::new(export.path).as_str().to_string();
            let source = snapshot
                .sources()
                .iter()
                .find(|source| source.path() == path)?;
            let text = std::str::from_utf8(source.bytes())
                .expect("captured package source text is valid UTF-8");
            derive_export_source_module_path(&SourceFile::new(source.path(), text))
                .is_ok()
                .then_some(path)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectDependencySnapshotError {
    MissingPackageName,
    PackageNameMismatch { expected: String, actual: String },
    VirtualSourceCatalog(VirtualSourceCatalogError),
}

impl fmt::Display for DirectDependencySnapshotError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPackageName => {
                write!(formatter, "direct dependency manifest has no package name")
            }
            Self::PackageNameMismatch { expected, actual } => write!(
                formatter,
                "direct dependency package name `{actual}` does not match requested package `{expected}`"
            ),
            Self::VirtualSourceCatalog(error) => error.fmt(formatter),
        }
    }
}

impl Error for DirectDependencySnapshotError {}

impl From<VirtualSourceCatalogError> for DirectDependencySnapshotError {
    fn from(error: VirtualSourceCatalogError) -> Self {
        Self::VirtualSourceCatalog(error)
    }
}

#[cfg(test)]
mod tests;
