use super::*;

pub(in crate::types) struct EffectFunctionIndex {
    by_identity: EffectFunctionPackages,
}

type EffectFunctionNames = HashMap<String, Vec<usize>>;

#[derive(Default)]
struct EffectFunctionModules {
    moduleless: EffectFunctionNames,
    modules: HashMap<String, EffectFunctionNames>,
}

#[derive(Default)]
struct EffectFunctionPackages {
    unpackaged: EffectFunctionModules,
    packages: HashMap<String, EffectFunctionModules>,
}

impl EffectFunctionIndex {
    pub(in crate::types) fn new(functions: &[FunctionSignature]) -> Self {
        let mut by_identity = EffectFunctionPackages::default();
        for (index, function) in functions.iter().enumerate() {
            #[cfg(test)]
            effect_inference_counters::record_function_lookup_work();
            let modules = match &function.package_name {
                Some(package) => by_identity.packages.entry(package.clone()).or_default(),
                None => &mut by_identity.unpackaged,
            };
            let names = match &function.module_name {
                Some(module) => modules.modules.entry(module.clone()).or_default(),
                None => &mut modules.moduleless,
            };
            names.entry(function.name.clone()).or_default().push(index);
        }
        Self { by_identity }
    }

    fn candidates<'a>(
        &'a self,
        functions: &'a [FunctionSignature],
        package: Option<&str>,
        module: Option<&str>,
        name: &str,
    ) -> impl Iterator<Item = &'a FunctionSignature> {
        #[cfg(test)]
        effect_inference_counters::record_function_lookup_work();
        let modules = match package {
            Some(package) => self.by_identity.packages.get(package),
            None => Some(&self.by_identity.unpackaged),
        };
        let names = modules.and_then(|modules| match module {
            Some(module) => modules.modules.get(module),
            None => Some(&modules.moduleless),
        });
        names
            .and_then(|names| names.get(name))
            .into_iter()
            .flatten()
            .map(|&index| {
                #[cfg(test)]
                effect_inference_counters::record_function_lookup_work();
                &functions[index]
            })
    }
}

/// Resolve inference call targets without dropping the importing owner package.
pub(in crate::types) fn effect_function_signature_path<'a>(
    segments: &[String],
    context: &ExprEffectContext<'a>,
    companion_access_targets: &BTreeMap<String, String>,
) -> Option<&'a FunctionSignature> {
    EffectFunctionResolver::new(context).resolve(segments, companion_access_targets)
}

// Both read-only effect arguments and shared lexical completion must use this
// resolver, including package ownership and companion visibility. The private
// signature map alone does not carry these access rules.
#[derive(Clone, Copy)]
pub(crate) struct EffectFunctionResolver<'a> {
    functions: &'a [FunctionSignature],
    index: &'a EffectFunctionIndex,
    uses: &'a [UseDecl],
    current_module: Option<&'a str>,
    current_package: Option<&'a str>,
    companion_access_targets: &'a BTreeMap<String, String>,
}

impl<'a> EffectFunctionResolver<'a> {
    pub(in crate::types) fn for_shape_query(
        functions: &'a [FunctionSignature],
        index: &'a EffectFunctionIndex,
        uses: &'a [UseDecl],
        current_module: Option<&'a str>,
        current_package: Option<&'a str>,
        companion_access_targets: &'a BTreeMap<String, String>,
    ) -> Self {
        Self {
            functions,
            index,
            uses,
            current_module,
            current_package,
            companion_access_targets,
        }
    }

    pub(in crate::types) fn new(context: &ExprEffectContext<'a>) -> Self {
        Self {
            functions: context.functions,
            index: context.function_lookup,
            uses: context.uses,
            current_module: context.current_module,
            current_package: context.current_package,
            companion_access_targets: context.companion_access_targets,
        }
    }

    pub(in crate::types) fn schema_helper(
        self,
        schema: &[String],
        helper_name_for: fn(&str) -> String,
    ) -> Option<&'a FunctionSignature> {
        let (name, qualifier) = schema.split_last()?;
        let mut path = qualifier.to_vec();
        path.push(helper_name_for(name));
        self.resolve(&path, self.companion_access_targets)
    }

    pub(in crate::types) fn declared_function(
        self,
        segments: &[String],
    ) -> Option<&'a FunctionSignature> {
        self.resolve(segments, self.companion_access_targets)
    }

    fn resolve(
        self,
        segments: &[String],
        companion_access_targets: &BTreeMap<String, String>,
    ) -> Option<&'a FunctionSignature> {
        match segments {
            [name] => self
                .index
                .candidates(
                    self.functions,
                    self.current_package,
                    self.current_module,
                    name,
                )
                .next()
                .or_else(|| {
                    let mut selected: Option<&FunctionSignature> = None;
                    for import in self.uses.iter().filter(|import| {
                        crate::name_recovery::use_decl_contributes_bare_exports(import)
                            && import.module_name.as_deref() == self.current_module
                            && import.importing_package.as_deref() == self.current_package
                    }) {
                        for signature in self
                            .index
                            .candidates(
                                self.functions,
                                import.resolved_target().package.as_deref(),
                                Some(import.name.as_str()),
                                name,
                            )
                            .filter(|signature| signature.visibility == Visibility::Public)
                        {
                            if selected.is_some_and(|previous| !std::ptr::eq(previous, signature)) {
                                return None;
                            }
                            selected = Some(signature);
                        }
                    }
                    selected
                }),
            [_, .., name] => {
                let use_decl = imported_use_for_path_in_owner(
                    self.uses,
                    &segments[..segments.len() - 1],
                    self.current_module,
                    self.current_package,
                )?;
                self.index
                    .candidates(
                        self.functions,
                        use_decl.resolved_target().package.as_deref(),
                        Some(use_decl.name.as_str()),
                        name,
                    )
                    .find(|function| {
                        imported_function_is_visible(
                            function,
                            use_decl,
                            self.current_module,
                            Some(companion_access_targets),
                        )
                    })
            }
            _ => None,
        }
    }
}
