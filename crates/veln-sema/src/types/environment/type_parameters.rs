use super::*;

#[cfg(test)]
thread_local! {
    static TYPE_PARAMETER_INDEX_ENTRIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static FUNCTION_TYPE_PARAMETER_PROVENANCE_WORK: std::cell::Cell<(usize, usize)> =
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

pub(super) fn function_type_parameter_provenance_index(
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

    pub(crate) fn for_function(
        function: &veln_ast::Function,
    ) -> TypeParameterIdentityContext<'static> {
        record_type_parameter_context(function.type_binders.len());
        TypeParameterIdentityContext {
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

pub(super) fn function_type_parameter_identity(
    function: &veln_ast::Function,
    ordinal: usize,
) -> String {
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

#[cfg(test)]
mod construction_tests {
    use super::*;

    #[test]
    fn function_parameters_derive_ordered_nonempty_names_and_owned_identities_from_binders() {
        let source = veln_source::SourceFile::new(
            "same.veln",
            "fn select<First, Second>(first: First, second: Second) -> Second\n second\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let mut identities = HashSet::new();
        for package in [None, Some("one"), Some("two")] {
            for owner in [None, Some("left"), Some("right")] {
                let mut function = module.functions[0].clone();
                function.package_name = package.map(str::to_string);
                function.module_name = owner.map(str::to_string);
                let parameters = TypeParameterIdentityContext::function_parameters(&function);
                let context = TypeParameterIdentityContext::for_function(&function);
                assert_eq!(parameters.len(), 2);
                for (ordinal, (parameter, binder)) in
                    parameters.iter().zip(&function.type_binders).enumerate()
                {
                    assert!(!parameter.name.is_empty());
                    assert_eq!(parameter.name, binder.name);
                    assert_eq!(parameter.span, binder.span);
                    assert_eq!(context.ordinal(&parameter.name), Some(ordinal));
                    assert_eq!(
                        context.identity(&parameter.name).as_deref(),
                        Some(parameter.identity.as_str())
                    );
                    assert!(TypeParameterIdentityContext::is_identity(
                        &parameter.identity
                    ));
                    assert!(identities.insert(parameter.identity.clone()));
                }
            }
        }
    }
}
