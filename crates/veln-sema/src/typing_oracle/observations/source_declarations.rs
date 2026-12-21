use super::*;
use crate::{
    adt::descriptors::AdtDescriptor, effects::KNOWN_EFFECT_LABELS, types::TypeEnvironment,
};
use veln_ast::{Function, SurfaceModule};

fn source_adt(environment: &TypeEnvironment, decl: &veln_ast::TypeDecl) -> Option<SourceAdt> {
    let registry = &environment.adts;
    let adt = source_adt_descriptor(registry, decl)?;
    let mut variants = Vec::with_capacity(adt.variants.len());
    for (variant, syntax) in adt.variants.iter().zip(&decl.variants) {
        if variant.kind != AdtVariantKind::Source
            || variant.name != *syntax.name.as_ref()?
            || variant.payload_fields.len() != syntax.fields.len()
            || !matches!(
                registry.variant_for_descriptor(adt, &variant.name),
                crate::adt::registry::VariantLookup::Found(_)
            )
        {
            return None;
        }
        let payloads = variant
            .payload_fields
            .iter()
            .map(|field| payload_template(&field.ty))
            .collect::<Option<_>>()?;
        variants.push((variant.name.clone(), payloads));
    }
    Some(SourceAdt {
        identity: adt.identity(),
        parameters: adt.type_parameters.clone(),
        variants,
    })
}

fn source_adt_descriptor<'a>(
    registry: &'a AdtRegistry,
    decl: &veln_ast::TypeDecl,
) -> Option<&'a AdtDescriptor> {
    let adt = registry.unique_descriptor_for_type_path(
        decl.name.as_deref()?,
        decl.params.len(),
        decl.module_name.as_deref(),
        &[],
    )?;
    if registry.declaration_span(adt) != Some(&decl.span)
        || registry.descriptor_is_quarantined(adt)
        || adt.variants.is_empty()
        || adt.variants.len() != decl.variants.len()
    {
        return None;
    }
    Some(adt)
}

/// Keep bodies in declaration order, including anonymous and duplicate declarations.
pub fn observe(module: &SurfaceModule) -> Vec<Body> {
    observe_module(module).1
}

/// A closed written row whose nominal labels resolve in the declaration owner.
pub struct DeclaredNominalRow {
    pub builtin: Vec<String>,
    pub nominal: Vec<String>,
}

fn declared_nominal_row(
    environment: &TypeEnvironment,
    function: &Function,
    signature_effects: &[String],
) -> Option<DeclaredNominalRow> {
    if function.effect_binder.is_some() {
        return None;
    }
    let mut builtin = BTreeSet::new();
    let mut nominal = BTreeSet::new();
    for label in function.effects.as_ref()? {
        if label.starts_with("...") {
            return None;
        }
        if KNOWN_EFFECT_LABELS.contains(&label.as_str()) {
            builtin.insert(label.clone());
        } else {
            nominal.insert(resolve_nominal_label(environment, function, label)?);
        }
    }
    // The finalized declaration may include effects not written in the row.
    // Those additions are not evidence of a fully written closed row.
    let observed = signature_effects.iter().collect::<BTreeSet<_>>();
    let resolved = builtin.iter().chain(&nominal).collect::<BTreeSet<_>>();
    (!nominal.is_empty() && observed == resolved).then(|| DeclaredNominalRow {
        builtin: builtin.into_iter().collect(),
        nominal: nominal.into_iter().collect(),
    })
}

fn resolve_nominal_label(
    environment: &TypeEnvironment,
    function: &Function,
    label: &str,
) -> Option<String> {
    let segments = label.split("::").map(str::to_owned).collect::<Vec<_>>();
    let effect = environment.user_effect_path_in_owner(
        &segments,
        function.module_name.as_deref(),
        function.package_name.as_deref(),
    )?;
    (!KNOWN_EFFECT_LABELS.contains(&effect.qualified_name.as_str()))
        .then(|| effect.qualified_name.clone())
}

/// Signature inputs for a selected function outside the observed source.
pub struct ExternalSignature {
    pub index: usize,
    pub parameters: Vec<Option<ObservedType>>,
    pub result: ObservedType,
    pub effects: Vec<String>,
    pub declared_nominal_row: Option<DeclaredNominalRow>,
}

/// A checked handler clause, not a callable declaration.
pub struct Clause {
    pub effect: String,
    pub operation: String,
    pub result: ObservedType,
    pub body: Body,
}

impl Clause {
    pub fn parameters(&self) -> impl Iterator<Item = (&str, &str, Option<&ObservedType>)> {
        self.body
            .clause_parameters
            .iter()
            .map(|(key, name, ty)| (key.as_str(), name.as_str(), ty.as_ref()))
    }
}

/// A local check against a module value's closed annotation, not publication.
pub struct Initializer {
    pub result: ObservedType,
    pub body: Body,
}

pub struct SourceObservation {
    pub types: Vec<SourceAdt>,
    pub bodies: Vec<(usize, Body)>,
    pub external: Vec<ExternalSignature>,
    pub clauses: HashMap<NodeId, Clause>,
    pub initializers: HashMap<NodeId, Initializer>,
}

/// Collect declarations and bodies from one resolved environment.
pub fn observe_module(module: &SurfaceModule) -> (Vec<SourceAdt>, Vec<Body>) {
    let observed = observe_source(module);
    (
        observed.types,
        observed.bodies.into_iter().map(|(_, body)| body).collect(),
    )
}

/// Check only bodies from `file` when supplied. Declaration resolution still
/// uses the complete loaded project, never a per-file reconstruction.
pub fn observe_source(module: &SurfaceModule) -> SourceObservation {
    crate::name_recovery::with_import_classification(module, || {
        PreparedObservation::new(module).source(None)
    })
}

/// A source path relative to its actual package, not to the consumer.
pub type OwnedSource<'a> = (&'a SourcePath, Option<&'a str>);

/// Stream separate source batches without rebuilding the project's type environment.
pub fn observe_project_sources<'a, E>(
    module: &SurfaceModule,
    sources: impl IntoIterator<Item = OwnedSource<'a>>,
    mut emit: impl FnMut(OwnedSource<'a>, SourceObservation) -> Result<(), E>,
) -> Result<(), E> {
    crate::name_recovery::with_import_classification(module, || {
        let mut prepared = PreparedObservation::new(module);
        for source in sources {
            emit(source, prepared.source(Some(source)))?;
        }
        Ok(())
    })
}

type SourceIndex<'a> = HashMap<OwnedSource<'a>, Vec<usize>>;

fn index_functions(functions: &[Function]) -> (Declarations, SourceIndex<'_>) {
    let mut declarations = Declarations::default();
    let mut by_file = SourceIndex::new();
    for (index, function) in functions.iter().enumerate() {
        declarations
            .0
            .entry((function.span.file.clone(), function.node_id))
            .or_default()
            .push(DeclarationSite {
                span: function.span.clone(),
                package: function.package_name.clone(),
                index,
            });
        by_file
            .entry((&function.span.file, function.package_name.as_deref()))
            .or_default()
            .push(index);
    }
    (declarations, by_file)
}

struct PreparedObservation<'a> {
    module: &'a SurfaceModule,
    environment: TypeEnvironment,
    declarations: Arc<Declarations>,
    types: Vec<SourceAdt>,
    interner: crate::analysis::VariantDiagnosticInterner,
    functions_by_file: SourceIndex<'a>,
    handlers_by_file: SourceIndex<'a>,
    values_by_file: SourceIndex<'a>,
}

impl<'a> PreparedObservation<'a> {
    fn new(module: &'a SurfaceModule) -> Self {
        let mut environment = TypeEnvironment::from_module(module);
        let mut interner = crate::analysis::VariantDiagnosticInterner::default();
        if !module.module_values.is_empty() {
            crate::analysis::check_module_values(module, &mut environment, &mut interner);
        }
        let (declarations, functions_by_file) = index_functions(&module.functions);
        let mut handlers_by_file: HashMap<_, Vec<_>> = HashMap::new();
        for (index, handler) in module.handlers.iter().enumerate() {
            handlers_by_file
                .entry((&handler.span.file, handler.package_name.as_deref()))
                .or_default()
                .push(index);
        }
        let mut values_by_file: HashMap<_, Vec<_>> = HashMap::new();
        for (index, value) in module.module_values.iter().enumerate() {
            values_by_file
                .entry((&value.span.file, value.package_name.as_deref()))
                .or_default()
                .push(index);
        }
        let types = module
            .types
            .iter()
            .filter_map(|d| source_adt(&environment, d))
            .collect();
        Self {
            module,
            environment,
            declarations: Arc::new(declarations),
            types,
            interner,
            functions_by_file,
            handlers_by_file,
            values_by_file,
        }
    }

    fn source(&mut self, file: Option<OwnedSource<'_>>) -> SourceObservation {
        let bodies = self.source_bodies(file);
        let clauses = self.source_clauses(file);
        let initializers = self.source_initializers(file);
        let external = if file.is_some() {
            self.referenced_external_signatures(
                bodies
                    .iter()
                    .map(|(_, body)| body)
                    .chain(clauses.values().map(|clause| &clause.body)),
            )
        } else {
            Vec::new()
        };
        SourceObservation {
            types: self.types.clone(),
            bodies,
            external,
            clauses,
            initializers,
        }
    }

    fn source_bodies(&mut self, file: Option<OwnedSource<'_>>) -> Vec<(usize, Body)> {
        let indexes = match file {
            Some(file) => self
                .functions_by_file
                .get(&file)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            None => &[],
        };
        let interner = &mut self.interner;
        let observe = |index| {
            Self::body(
                self.module,
                &self.environment,
                &self.declarations,
                interner,
                index,
                file,
            )
        };
        match file {
            Some(_) => indexes.iter().copied().map(observe).collect(),
            None => (0..self.module.functions.len()).map(observe).collect(),
        }
    }

    fn source_clauses(&self, file: Option<OwnedSource<'_>>) -> HashMap<NodeId, Clause> {
        let mut clauses = HashMap::new();
        let observe_handler = |index: usize| {
            let handler = &self.module.handlers[index];
            for clause in &handler.operation_clauses {
                let input = Body {
                    declarations: Arc::clone(&self.declarations),
                    observed_source: file
                        .map(|(path, owner)| (path.clone(), owner.map(str::to_owned))),
                    ..Body::default()
                };
                if let Some(observed) =
                    crate::analysis::observe_clause(handler, clause, &self.environment, input)
                {
                    clauses.insert(clause.node_id, observed);
                }
            }
        };
        if let Some(file) = file {
            if let Some(indexes) = self.handlers_by_file.get(&file) {
                indexes.iter().copied().for_each(observe_handler);
            }
        } else {
            (0..self.module.handlers.len()).for_each(observe_handler);
        }
        clauses
    }

    fn source_initializers(
        &mut self,
        file: Option<OwnedSource<'_>>,
    ) -> HashMap<NodeId, Initializer> {
        let mut initializers = HashMap::new();
        let observe_initializer = |index: usize| {
            let value = &self.module.module_values[index];
            let input = Body::default();
            if let Some(observed) = crate::analysis::observe_initializer(
                value,
                index,
                &self.environment,
                &mut self.interner,
                input,
            ) {
                initializers.insert(value.node_id, observed);
            }
        };
        if let Some(file) = file {
            if let Some(indexes) = self.values_by_file.get(&file) {
                indexes.iter().copied().for_each(observe_initializer);
            }
        } else {
            (0..self.module.module_values.len()).for_each(observe_initializer);
        }
        initializers
    }

    fn referenced_external_signatures<'b>(
        &self,
        bodies: impl Iterator<Item = &'b Body>,
    ) -> Vec<ExternalSignature> {
        let external_index = |d| match d {
            Declaration::External(index) => Some(index),
            _ => None,
        };
        let selected: BTreeSet<_> = bodies
            .flat_map(|body| {
                body.function_references
                    .values()
                    .copied()
                    .chain(body.decisions.values().filter_map(|d| d.declaration))
                    .filter_map(external_index)
            })
            .collect();
        selected
            .into_iter()
            .filter_map(|index| self.external(index))
            .collect()
    }

    fn body(
        module: &SurfaceModule,
        environment: &TypeEnvironment,
        declarations: &Arc<Declarations>,
        interner: &mut crate::analysis::VariantDiagnosticInterner,
        index: usize,
        file: Option<OwnedSource<'_>>,
    ) -> (usize, Body) {
        let function = &module.functions[index];
        let mut body = crate::analysis::observe_body(
            function,
            environment,
            interner,
            Body {
                declarations: Arc::clone(declarations),
                observed_source: file.map(|(path, owner)| (path.clone(), owner.map(str::to_owned))),
                ..Body::default()
            },
        );
        if let Some(signature) = environment.function_for(function) {
            body.parameters = parameters(function, signature);
            body.result = ObservedType::ground(&signature.return_type);
            body.signature_effects = signature.effects.clone();
            body.declared_nominal_row =
                declared_nominal_row(environment, function, &signature.effects);
        }
        (index, body)
    }

    fn external(&self, index: usize) -> Option<ExternalSignature> {
        let function = &self.module.functions[index];
        if function.params.iter().any(|param| param.ty.is_none()) || function.return_type.is_none()
        {
            return None;
        }
        let signature = self.environment.function_for(function)?;
        let result = ObservedType::ground(&signature.return_type)?;
        let parameters = parameters(function, signature);
        parameters
            .iter()
            .all(Option::is_some)
            .then(|| ExternalSignature {
                index,
                parameters,
                result,
                effects: signature.effects.clone(),
                declared_nominal_row: declared_nominal_row(
                    &self.environment,
                    function,
                    &signature.effects,
                ),
            })
    }
}

fn parameters(
    function: &Function,
    signature: &crate::types::FunctionSignature,
) -> Vec<Option<ObservedType>> {
    // Recovery keeps every fixed type but only the last variadic element.
    // Keep each observation at its source position.
    let mut fixed = signature.params.iter();
    let last_rest = function.params.iter().rposition(|p| p.is_variadic);
    function
        .params
        .iter()
        .enumerate()
        .map(|(i, param)| {
            let ty = if !param.is_variadic {
                fixed.next()
            } else if Some(i) == last_rest {
                signature.variadic.as_ref()
            } else {
                None
            };
            ty.and_then(ObservedType::ground)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declaration_selection_distinguishes_the_same_span_in_different_packages() {
        let source = veln_source::SourceFile::new("main.veln", "fn sample() -> Int\n  1\nend\n");
        let parsed = veln_syntax::parse(&source);
        let mut module = veln_ast::lower_surface_ast(&parsed.tree);
        let mut dependency = module.functions[0].clone();
        dependency.package_name = Some("demo/dependency".into());
        module.functions.push(dependency);
        let observed = PreparedObservation::new(&module);
        let root = &module.functions[0];
        let dependency = &module.functions[1];
        assert_eq!(root.span, dependency.span);
        assert_eq!(root.node_id, dependency.node_id);
        let body = Body {
            declarations: observed.declarations,
            observed_source: Some((source.path().clone(), None)),
            ..Body::default()
        };
        assert!(
            matches!(body.source_declaration(root.node_id, &root.span, None),
            Some(Declaration::Source(id)) if id == root.node_id)
        );
        assert!(matches!(
            body.source_declaration(
                dependency.node_id,
                &dependency.span,
                Some("demo/dependency")
            ),
            Some(Declaration::External(1))
        ));
        assert!(
            body.source_declaration(dependency.node_id, &dependency.span, Some("demo/other"))
                .is_none()
        );
    }
}
