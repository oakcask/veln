use super::*;
mod imports;
pub(super) use imports::ImportSelectionIndex;
use imports::{
    blocked_exact_import_paths, blocked_import_aliases, classify_use_declarations,
    duplicate_import_targets, invalid_import_names,
};

#[derive(Default)]
pub(crate) struct ReachabilityCache {
    #[cfg(test)]
    pub(super) function_targets: OnceCell<ReachabilityIndex>,
    pub(super) separated_function_targets: OnceCell<ReachabilityIndex>,
    pub(super) direct_callees: RefCell<HashMap<ReachableFunction, Vec<ReachableFunction>>>,
}

pub(super) struct ReachabilityIndex {
    pub(super) alias_dependencies: HashMap<ReachableFunctionAlias, ReachableFunctionAlias>,
    pub(super) function_targets: FunctionTargetIndex,
    functions_by_name: HashMap<(FunctionKind, String), Vec<FunctionRef>>,
    functions_by_qualified_name:
        HashMap<(FunctionKind, Option<String>, String, String), Vec<FunctionRef>>,
}

impl ReachabilityIndex {
    pub(super) fn new(
        inputs: &ReachabilityInputs<'_>,
        function_targets: Vec<FunctionTarget>,
        alias_dependencies: HashMap<ReachableFunctionAlias, ReachableFunctionAlias>,
    ) -> Self {
        let mut functions_by_name = HashMap::<(FunctionKind, String), Vec<FunctionRef>>::new();
        let mut functions_by_qualified_name =
            HashMap::<(FunctionKind, Option<String>, String, String), Vec<FunctionRef>>::new();
        for function_ref in inputs.function_refs() {
            let function = inputs.function(function_ref);
            let Some(name) = &function.name else {
                continue;
            };
            functions_by_name
                .entry((function.kind, name.clone()))
                .or_default()
                .push(function_ref);
            if let Some(module_name) = &function.module_name {
                functions_by_qualified_name
                    .entry((
                        function.kind,
                        function.package_name.clone(),
                        module_name.clone(),
                        name.clone(),
                    ))
                    .or_default()
                    .push(function_ref);
            }
        }
        Self {
            alias_dependencies,
            function_targets: FunctionTargetIndex::new(function_targets),
            functions_by_name,
            functions_by_qualified_name,
        }
    }

    pub(super) fn function_refs(&self, key: &ReachableFunction) -> &[FunctionRef] {
        if let Some(module_name) = &key.module_name {
            self.functions_by_qualified_name
                .get(&(
                    key.kind,
                    key.package_name.clone(),
                    module_name.clone(),
                    key.name.clone(),
                ))
                .map(Vec::as_slice)
                .unwrap_or_default()
        } else {
            self.functions_by_name
                .get(&(key.kind, key.name.clone()))
                .map(Vec::as_slice)
                .unwrap_or_default()
        }
    }
}

pub(super) struct ReachabilityInputs<'a> {
    pub(super) standard: Option<&'a SurfaceModule>,
    pub(super) application: &'a SurfaceModule,
    use_index: UseIndex<'a>,
}

impl<'a> ReachabilityInputs<'a> {
    #[cfg(test)]
    pub(super) fn combined(module: &'a SurfaceModule) -> Self {
        Self {
            standard: None,
            application: module,
            use_index: UseIndex::new(None, module),
        }
    }

    pub(super) fn separated(standard: &'a SurfaceModule, application: &'a SurfaceModule) -> Self {
        Self {
            standard: Some(standard),
            application,
            use_index: UseIndex::new(Some(standard), application),
        }
    }

    pub(super) fn module_header(&self) -> Option<veln_ast::ModuleHeader> {
        self.application
            .module
            .clone()
            .or_else(|| self.standard.and_then(|module| module.module.clone()))
    }

    pub(super) fn cloned_declarations<T: Clone + 'a>(
        &self,
        select: impl Fn(&'a SurfaceModule) -> &'a [T],
    ) -> Vec<T> {
        self.standard
            .into_iter()
            .flat_map(|module| select(module).iter())
            .chain(select(self.application).iter())
            .cloned()
            .collect()
    }

    pub(super) fn function_refs(&self) -> impl Iterator<Item = FunctionRef> + '_ {
        let standard_len = self.standard.map_or(0, |module| module.functions.len());
        (0..standard_len)
            .map(|index| FunctionRef {
                input: ReachabilityInput::Standard,
                index,
            })
            .chain(
                (0..self.application.functions.len()).map(|index| FunctionRef {
                    input: ReachabilityInput::Application,
                    index,
                }),
            )
    }

    pub(super) fn functions(&self) -> impl Iterator<Item = &'a Function> + '_ {
        self.standard
            .into_iter()
            .flat_map(|module| module.functions.iter())
            .chain(self.application.functions.iter())
    }

    pub(super) fn function(&self, function_ref: FunctionRef) -> &'a Function {
        match function_ref.input {
            ReachabilityInput::Standard => {
                &self
                    .standard
                    .expect("standard function ref should have standard input")
                    .functions[function_ref.index]
            }
            ReachabilityInput::Application => &self.application.functions[function_ref.index],
        }
    }

    pub(super) fn uses(&self) -> Vec<&'a UseDecl> {
        self.use_index.valid.clone()
    }

    pub(super) fn cloned_uses(&self) -> Vec<UseDecl> {
        self.standard
            .into_iter()
            .chain(std::iter::once(self.application))
            .flat_map(|module| &module.uses)
            .map(|declaration| {
                let mut retained = declaration.clone();
                if let Some(corrected) = self
                    .use_index
                    .corrected_duplicate_targets
                    .get(&use_decl_key(declaration))
                {
                    // Keep the duplicate identity after its declarations are pruned.
                    // Written spelling and invalid-name spans still diagnose the target.
                    retained.name.clone_from(corrected);
                }
                retained
            })
            .collect()
    }

    pub(super) fn corrected_duplicate_import_contains(&self, span: &SourceSpan) -> bool {
        self.standard
            .into_iter()
            .chain(std::iter::once(self.application))
            .flat_map(|module| &module.uses)
            .any(|declaration| {
                self.use_index
                    .corrected_duplicate_targets
                    .contains_key(&use_decl_key(declaration))
                    && span_contains(&declaration.span, span)
            })
    }

    pub(super) fn import_selections(&self) -> &ImportSelectionIndex<'a> {
        &self.use_index.selections
    }

    pub(super) fn invalid_uses_with_segments(
        &self,
    ) -> impl Iterator<Item = (&'a UseDecl, &[&'a veln_ast::InvalidName])> + '_ {
        self.use_index
            .invalid
            .iter()
            .map(|invalid| (invalid.declaration, invalid.module_path_segments.as_slice()))
    }

    pub(super) fn aliases(&self) -> impl Iterator<Item = &'a veln_ast::PublicAlias> + '_ {
        self.standard
            .into_iter()
            .flat_map(|module| module.aliases.iter())
            .chain(self.application.aliases.iter())
    }

    pub(super) fn handlers(&self) -> Vec<&'a veln_ast::HandlerDecl> {
        self.standard
            .into_iter()
            .flat_map(|module| module.handlers.iter())
            .chain(self.application.handlers.iter())
            .collect()
    }

    pub(super) fn types(&self) -> impl Iterator<Item = &'a veln_ast::TypeDecl> + '_ {
        self.standard
            .into_iter()
            .flat_map(|module| module.types.iter())
            .chain(self.application.types.iter())
    }

    pub(super) fn invalid_names(&self) -> impl Iterator<Item = &'a veln_ast::InvalidName> + '_ {
        self.standard
            .into_iter()
            .flat_map(|module| module.invalid_names.iter())
            .chain(self.application.invalid_names.iter())
    }
}

struct UseIndex<'a> {
    valid: Vec<&'a UseDecl>,
    invalid: Vec<InvalidUse<'a>>,
    selections: ImportSelectionIndex<'a>,
    corrected_duplicate_targets: HashMap<usize, String>,
}

struct InvalidUse<'a> {
    declaration: &'a UseDecl,
    module_path_segments: Vec<&'a veln_ast::InvalidName>,
}

type UseTarget = veln_ast::ResolvedImportTarget;
type InvalidNameSpans = HashSet<(veln_source::SourcePath, usize, usize)>;

impl<'a> UseIndex<'a> {
    fn new(standard: Option<&'a SurfaceModule>, application: &'a SurfaceModule) -> Self {
        let modules = standard
            .into_iter()
            .chain(std::iter::once(application))
            .collect::<Vec<_>>();
        let declarations = modules
            .iter()
            .flat_map(|module| module.uses.iter())
            .collect::<Vec<_>>();
        let exact_paths = declarations
            .iter()
            .map(|declaration| (use_decl_key(declaration), use_decl_exact_paths(declaration)))
            .collect::<HashMap<_, _>>();
        let blocked_aliases = blocked_import_aliases(&declarations);
        let (duplicate_targets, corrected_duplicate_targets) =
            duplicate_import_targets(&declarations, &modules);
        let (invalid_segments_by_file, invalid_alias_spans) = invalid_import_names(&modules);
        let blocked_exact_paths = blocked_exact_import_paths(
            &declarations,
            &exact_paths,
            &invalid_segments_by_file,
            &invalid_alias_spans,
            &duplicate_targets,
        );
        let (valid, invalid) = classify_use_declarations(
            &declarations,
            &invalid_segments_by_file,
            &invalid_alias_spans,
            &duplicate_targets,
            &blocked_aliases,
        );
        let blocked = BlockedImports {
            aliases: blocked_aliases,
            exact_paths: blocked_exact_paths,
        };
        let selections =
            ImportSelectionIndex::new(&declarations, &exact_paths, &valid, &invalid, &blocked);
        Self {
            valid,
            invalid,
            selections,
            corrected_duplicate_targets,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct FunctionRef {
    pub(super) input: ReachabilityInput,
    pub(super) index: usize,
}

#[derive(Clone, Copy)]
pub(super) enum ReachabilityInput {
    Standard,
    Application,
}

pub(super) struct FunctionTargetIndex {
    pub(super) all: Vec<FunctionTarget>,
    by_name: HashMap<String, Vec<usize>>,
    by_qualified_name: HashMap<(Option<String>, String, String), Vec<usize>>,
    by_shape: HashMap<FunctionShape, Vec<usize>>,
}

impl FunctionTargetIndex {
    pub(super) fn new(all: Vec<FunctionTarget>) -> Self {
        let mut by_name = HashMap::<String, Vec<usize>>::new();
        let mut by_qualified_name = HashMap::<(Option<String>, String, String), Vec<usize>>::new();
        let mut by_shape = HashMap::<FunctionShape, Vec<usize>>::new();
        for (index, target) in all.iter().enumerate() {
            by_name.entry(target.name.clone()).or_default().push(index);
            if let Some(module_name) = &target.module_name {
                by_qualified_name
                    .entry((
                        target.package_name.clone(),
                        module_name.clone(),
                        target.name.clone(),
                    ))
                    .or_default()
                    .push(index);
            }
            by_shape
                .entry(target.shape.clone())
                .or_default()
                .push(index);
        }
        Self {
            all,
            by_name,
            by_qualified_name,
            by_shape,
        }
    }

    pub(super) fn named(&self, name: &str) -> impl Iterator<Item = &FunctionTarget> {
        self.by_name
            .get(name)
            .into_iter()
            .flatten()
            .map(|index| &self.all[*index])
    }

    pub(super) fn qualified(
        &self,
        package_name: Option<&str>,
        module_name: &str,
        name: &str,
    ) -> impl Iterator<Item = &FunctionTarget> {
        self.by_qualified_name
            .get(&(
                package_name.map(str::to_string),
                module_name.to_string(),
                name.to_string(),
            ))
            .into_iter()
            .flatten()
            .map(|index| &self.all[*index])
    }

    pub(super) fn shaped(&self, shape: &FunctionShape) -> impl Iterator<Item = &FunctionTarget> {
        self.by_shape
            .get(shape)
            .into_iter()
            .flatten()
            .map(|index| &self.all[*index])
    }
}
