mod body_traversal;
mod dependency_graph;
#[cfg(test)]
mod dependency_tests;
mod handler_bodies;
#[cfg(test)]
mod input_context_tests;
#[cfg(test)]
mod pipeline_tests;
#[cfg(test)]
mod row_argument_tests;

use body_traversal::{ActiveHandledEffects, visit_effect_expr, visit_function_body_expressions};
use dependency_graph::effect_dependency_graph;
use handler_bodies::{collect_private_handler_effects, handler_parameter_bindings};

use super::*;

use crate::adt::registry::AdtRegistry;
use crate::type_syntax::parse_type_or_unknown;

pub(super) type EffectFunctionKey = crate::semantic_model::FunctionKey;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum EffectDependencyNode {
    Function(EffectFunctionKey),
    PrivateHandler(EffectFunctionKey),
}

#[derive(Clone, Copy)]
struct FunctionEffectContext<'a> {
    in_defer: bool,
    uses: &'a [UseDecl],
    adts: &'a AdtRegistry,
    value_environment: &'a EffectModuleValues<'a>,
    functions: &'a [FunctionSignature],
    function_lookup: &'a EffectFunctionIndex,
    explicit_calls: &'a Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    argument_types: &'a std::cell::OnceCell<CheckedEffectArgumentTypes>,
    user_effects: &'a [EffectSignature],
    handlers: &'a [HandlerSignature],
    effects_by_function: &'a EffectsByFunction,
    declared_function_effects: &'a BTreeMap<EffectFunctionKey, Vec<String>>,
    companion_access_targets: &'a BTreeMap<String, String>,
    companion_effect_access_targets: &'a BTreeMap<String, CompanionAccessTarget>,
}

impl FunctionEffectContext<'_> {
    fn expression_context<'a>(
        &'a self,
        current_module: Option<&'a str>,
        current_package: Option<&'a str>,
        bindings: &'a PrivateBindings,
    ) -> ExprEffectContext<'a> {
        ExprEffectContext {
            in_defer: self.in_defer,
            retry_generic_arguments: true,
            incomplete_argument: None,
            uses: self.uses,
            current_module,
            current_package,
            bindings,
            adts: self.adts,
            value_environment: self.value_environment,
            functions: self.functions,
            function_lookup: self.function_lookup,
            explicit_calls: self.explicit_calls,
            argument_types: self.argument_types,
            effects_by_function: self.effects_by_function,
            companion_access_targets: self.companion_access_targets,
            companion_effect_access_targets: self.companion_effect_access_targets,
            user_effects: self.user_effects,
            handlers: self.handlers,
        }
    }
}

struct HandlerEffectContext<'a> {
    module: &'a SurfaceModule,
    adts: &'a AdtRegistry,
    value_environment: &'a EffectModuleValues<'a>,
    uses: &'a [UseDecl],
    user_effects: &'a [EffectSignature],
    functions: &'a [FunctionSignature],
    function_lookup: &'a EffectFunctionIndex,
    explicit_calls: &'a Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    argument_types: &'a std::cell::OnceCell<CheckedEffectArgumentTypes>,
    effects_by_function: &'a EffectsByFunction,
    declared_function_effects: &'a BTreeMap<EffectFunctionKey, Vec<String>>,
    handlers: &'a [HandlerSignature],
    companion_access_targets: &'a BTreeMap<String, String>,
    companion_effect_access_targets: &'a BTreeMap<String, CompanionAccessTarget>,
}

impl HandlerEffectContext<'_> {
    fn function_context(&self) -> FunctionEffectContext<'_> {
        FunctionEffectContext {
            in_defer: false,
            uses: self.uses,
            adts: self.adts,
            value_environment: self.value_environment,
            functions: self.functions,
            function_lookup: self.function_lookup,
            explicit_calls: self.explicit_calls,
            argument_types: self.argument_types,
            user_effects: self.user_effects,
            handlers: self.handlers,
            effects_by_function: self.effects_by_function,
            declared_function_effects: self.declared_function_effects,
            companion_access_targets: self.companion_access_targets,
            companion_effect_access_targets: self.companion_effect_access_targets,
        }
    }
}

pub(super) fn infer_function_and_private_handler_effects(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    user_effects: &[EffectSignature],
    handlers: &mut [HandlerSignature],
    prepared_adts: Option<Arc<AdtRegistry>>,
    value_environment: &TypeEnvironment,
    explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
) {
    EffectInference::new(
        module,
        functions,
        user_effects,
        handlers,
        prepared_adts,
        value_environment,
        explicit_calls,
    )
    .run();
}

pub(super) type EffectsByFunction = BTreeMap<EffectFunctionKey, FunctionEffectFact>;

pub(super) struct FunctionEffectFact {
    pub(super) effects: Vec<String>,
    pub(super) visibility: Visibility,
}

struct EffectInference<'a> {
    module: &'a SurfaceModule,
    uses: Arc<[UseDecl]>,
    adts: Arc<AdtRegistry>,
    value_environment: EffectModuleValues<'a>,
    functions: &'a mut [FunctionSignature],
    function_lookup: EffectFunctionIndex,
    explicit_calls: &'a Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    argument_types: std::cell::OnceCell<CheckedEffectArgumentTypes>,
    user_effects: &'a [EffectSignature],
    handlers: &'a mut [HandlerSignature],
    graph: EffectDependencyGraph,
    companion_access_targets: BTreeMap<String, String>,
    companion_effect_access_targets: BTreeMap<String, CompanionAccessTarget>,
    clause_companion_access_targets: BTreeMap<String, String>,
    effects_by_function: EffectsByFunction,
    declared_function_effects: BTreeMap<EffectFunctionKey, Vec<String>>,
    handler_index: BTreeMap<EffectFunctionKey, usize>,
    function_index: BTreeMap<EffectFunctionKey, usize>,
    aliases_by_declaration: BTreeMap<EffectFunctionKey, Vec<usize>>,
    function_ast_by_key: BTreeMap<EffectFunctionKey, &'a Function>,
    queue: VecDeque<EffectDependencyNode>,
    queued: BTreeSet<EffectDependencyNode>,
    evaluated: BTreeSet<EffectDependencyNode>,
    recursive_nodes: BTreeSet<EffectDependencyNode>,
}

impl<'a> EffectInference<'a> {
    fn new(
        module: &'a SurfaceModule,
        functions: &'a mut [FunctionSignature],
        user_effects: &'a [EffectSignature],
        handlers: &'a mut [HandlerSignature],
        prepared_adts: Option<Arc<AdtRegistry>>,
        value_environment: &'a TypeEnvironment,
        explicit_calls: &'a Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) -> Self {
        let adts = prepared_adts.unwrap_or_else(|| Arc::new(AdtRegistry::from_module(module)));
        let function_lookup = EffectFunctionIndex::new(functions);
        let effects_by_function = effect_lookup_map(functions);
        let mut inference = Self {
            module,
            uses: adts.import_scope(),
            adts: adts.clone(),
            value_environment: EffectModuleValues::new(module, value_environment),
            companion_access_targets: companion_function_access_targets(module),
            companion_effect_access_targets: companion_access_target_infos(module),
            clause_companion_access_targets: companion_access_targets_for_signatures(functions),
            effects_by_function,
            declared_function_effects: declared_function_effects(module, user_effects, &adts),
            handler_index: handler_signature_index(handlers),
            function_index: function_signature_index(functions),
            aliases_by_declaration: alias_declaration_index(functions),
            function_ast_by_key: function_ast_index(module),
            queue: VecDeque::new(),
            queued: BTreeSet::new(),
            evaluated: BTreeSet::new(),
            recursive_nodes: BTreeSet::new(),
            graph: EffectDependencyGraph::new(),
            functions,
            function_lookup,
            explicit_calls,
            argument_types: std::cell::OnceCell::new(),
            user_effects,
            handlers,
        };
        let graph = effect_dependency_graph(module, &inference.function_context());
        inference.recursive_nodes = graph.recursive_nodes();
        inference.queue = graph.ordered_nodes.iter().cloned().collect();
        inference.queued = graph.nodes.clone();
        inference.graph = graph;
        inference
    }

    fn run(mut self) {
        while let Some(node) = self.queue.pop_front() {
            self.queued.remove(&node);
            let is_reevaluation = self.evaluated.contains(&node);
            let Some(changed) = self.evaluate_node(&node, is_reevaluation) else {
                continue;
            };
            self.evaluated.insert(node.clone());
            if changed {
                self.enqueue_dependents(&node);
            }
        }
    }

    fn evaluate_node(
        &mut self,
        node: &EffectDependencyNode,
        is_reevaluation: bool,
    ) -> Option<bool> {
        if is_reevaluation {
            #[cfg(test)]
            effect_inference_counters::record_changed_reevaluation();
        }
        match node {
            EffectDependencyNode::Function(function_key) => self.evaluate_function(function_key),
            EffectDependencyNode::PrivateHandler(qualified_name) => {
                self.evaluate_handler(qualified_name)
            }
        }
    }

    fn evaluate_function(&mut self, function_key: &EffectFunctionKey) -> Option<bool> {
        let function = self.function_ast_by_key.get(function_key).copied()?;
        let mut inferred = collect_function_body_effects(function, &self.function_context());
        if self
            .recursive_nodes
            .contains(&EffectDependencyNode::Function(function_key.clone()))
        {
            // Keep the existing conservative growing solution inside recursive
            // effect components. Removing a callback's bound-conflicting
            // effect can enable the same call that produces it, so recursive
            // recovery must not oscillate between acceptance and rejection.
            if let Some(previous) = self.effects_by_function.get(function_key) {
                let mut retained = previous.effects.clone();
                for effect in inferred {
                    push_unique_effect(&mut retained, &effect);
                }
                inferred = retained;
            }
        }
        let changed = self
            .effects_by_function
            .get(function_key)
            .map(|fact| &fact.effects)
            != Some(&inferred);
        if changed {
            self.update_function_effects(function_key, inferred);
        }
        Some(changed)
    }

    fn evaluate_handler(&mut self, qualified_name: &EffectFunctionKey) -> Option<bool> {
        let index = self.handler_index.get(qualified_name).copied()?;
        let inferred = collect_private_handler_effects(
            &self.handlers[index],
            &HandlerEffectContext {
                module: self.module,
                adts: &self.adts,
                value_environment: &self.value_environment,
                uses: &self.uses,
                user_effects: self.user_effects,
                functions: self.functions,
                function_lookup: &self.function_lookup,
                explicit_calls: self.explicit_calls,
                argument_types: &self.argument_types,
                effects_by_function: &self.effects_by_function,
                declared_function_effects: &self.declared_function_effects,
                handlers: self.handlers,
                companion_access_targets: &self.clause_companion_access_targets,
                companion_effect_access_targets: &self.companion_effect_access_targets,
            },
        );
        let changed = self.handlers[index].effects != inferred;
        if changed {
            self.handlers[index].effects = inferred;
        }
        Some(changed)
    }

    fn function_context(&self) -> FunctionEffectContext<'_> {
        FunctionEffectContext {
            in_defer: false,
            uses: &self.uses,
            adts: &self.adts,
            value_environment: &self.value_environment,
            functions: self.functions,
            function_lookup: &self.function_lookup,
            explicit_calls: self.explicit_calls,
            argument_types: &self.argument_types,
            user_effects: self.user_effects,
            handlers: self.handlers,
            effects_by_function: &self.effects_by_function,
            declared_function_effects: &self.declared_function_effects,
            companion_access_targets: &self.companion_access_targets,
            companion_effect_access_targets: &self.companion_effect_access_targets,
        }
    }

    fn update_function_effects(&mut self, function_key: &EffectFunctionKey, inferred: Vec<String>) {
        // Argument checking shares the signature snapshot, including effects learned
        // by later worklist evaluations. Return types are fixed during this pass.
        if let Some(argument_types) = self.argument_types.get_mut() {
            argument_types.update_effects(function_key, &inferred);
        }
        let visibility = self
            .function_index
            .get(function_key)
            .map(|index| self.functions[*index].visibility)
            .unwrap_or(Visibility::Private);
        self.effects_by_function.insert(
            function_key.clone(),
            FunctionEffectFact {
                effects: inferred.clone(),
                visibility,
            },
        );
        if let Some(index) = self.function_index.get(function_key).copied() {
            self.functions[index].effects = inferred.clone();
        }
        for index in self
            .aliases_by_declaration
            .get(function_key)
            .into_iter()
            .flatten()
        {
            let alias = &mut self.functions[*index];
            alias.effects = inferred.clone();
            let key = (
                alias.package_name.clone(),
                alias.module_name.clone(),
                alias.name.clone(),
            );
            self.effects_by_function.insert(
                key.clone(),
                FunctionEffectFact {
                    effects: inferred.clone(),
                    visibility: alias.visibility,
                },
            );
            if let Some(argument_types) = self.argument_types.get_mut() {
                argument_types.update_effects(&key, &inferred);
            }
        }
    }

    fn enqueue_dependents(&mut self, node: &EffectDependencyNode) {
        let Some(dependents) = self.graph.dependents.get(node) else {
            return;
        };
        for dependent in dependents {
            if self.queued.insert(dependent.clone()) {
                self.queue.push_back(dependent.clone());
            }
        }
    }
}

fn effect_lookup_map(functions: &[FunctionSignature]) -> EffectsByFunction {
    functions
        .iter()
        .map(|function| {
            (
                (
                    function.package_name.clone(),
                    function.module_name.clone(),
                    function.name.clone(),
                ),
                FunctionEffectFact {
                    effects: function.effects.clone(),
                    visibility: function.visibility,
                },
            )
        })
        .collect()
}

fn alias_declaration_index(
    functions: &[FunctionSignature],
) -> BTreeMap<EffectFunctionKey, Vec<usize>> {
    let mut aliases = BTreeMap::<_, Vec<_>>::new();
    for (index, function) in functions.iter().enumerate() {
        if let Some(declaration) = &function.alias_declaration {
            aliases
                .entry((
                    declaration.package_name.clone(),
                    declaration.module_name.clone(),
                    declaration.name.clone(),
                ))
                .or_default()
                .push(index);
        }
    }
    aliases
}

fn handler_signature_index(handlers: &[HandlerSignature]) -> BTreeMap<EffectFunctionKey, usize> {
    handlers
        .iter()
        .enumerate()
        .map(|(index, handler)| {
            (
                (
                    handler.package_name.clone(),
                    handler.module_name.clone(),
                    handler.name.clone(),
                ),
                index,
            )
        })
        .collect()
}

fn function_signature_index(functions: &[FunctionSignature]) -> BTreeMap<EffectFunctionKey, usize> {
    functions
        .iter()
        .enumerate()
        .map(|(index, function)| {
            (
                (
                    function.package_name.clone(),
                    function.module_name.clone(),
                    function.name.clone(),
                ),
                index,
            )
        })
        .collect()
}

fn function_ast_index(module: &SurfaceModule) -> BTreeMap<EffectFunctionKey, &Function> {
    module
        .functions
        .iter()
        .filter(|function| function.kind == FunctionKind::Function)
        .filter_map(|function| {
            Some((
                (
                    function.package_name.clone(),
                    function.module_name.clone(),
                    function.name.clone()?,
                ),
                function,
            ))
        })
        .collect()
}

struct EffectDependencyGraph {
    nodes: BTreeSet<EffectDependencyNode>,
    ordered_nodes: Vec<EffectDependencyNode>,
    dependents: BTreeMap<EffectDependencyNode, BTreeSet<EffectDependencyNode>>,
}

impl EffectDependencyGraph {
    fn new() -> Self {
        Self {
            nodes: BTreeSet::new(),
            ordered_nodes: Vec::new(),
            dependents: BTreeMap::new(),
        }
    }

    fn recursive_nodes(&self) -> BTreeSet<EffectDependencyNode> {
        let positions = self
            .ordered_nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node, index))
            .collect::<BTreeMap<_, _>>();
        let edges = self
            .ordered_nodes
            .iter()
            .map(|node| {
                self.dependents
                    .get(node)
                    .into_iter()
                    .flatten()
                    .filter_map(|dependent| positions.get(dependent).copied())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        crate::graph::strongly_connected_index_components(&edges)
            .into_iter()
            .filter(|members| {
                members.len() > 1
                    || members
                        .first()
                        .is_some_and(|index| edges[*index].contains(index))
            })
            .flatten()
            .map(|index| self.ordered_nodes[index].clone())
            .collect()
    }

    fn insert_node(&mut self, node: EffectDependencyNode) {
        if self.nodes.insert(node.clone()) {
            self.ordered_nodes.push(node);
        }
    }

    fn insert_dependency(
        &mut self,
        dependency: EffectDependencyNode,
        dependent: EffectDependencyNode,
    ) {
        self.dependents
            .entry(dependency)
            .or_default()
            .insert(dependent);
    }
}

fn declared_function_effects(
    module: &SurfaceModule,
    effects: &[EffectSignature],
    adts: &AdtRegistry,
) -> BTreeMap<EffectFunctionKey, Vec<String>> {
    let quarantined_uses = crate::name_recovery::quarantined_use_decls(module);
    let access = companion_access_target_infos(module);
    let uses = adts.import_scope();
    module
        .functions
        .iter()
        .filter_map(|function| {
            let key = (
                function.package_name.clone(),
                function.module_name.clone(),
                function.name.clone()?,
            );
            Some((
                key,
                super::signature_collection::canonical_declared_effects(
                    function.effects.clone().unwrap_or_default(),
                    &uses,
                    &quarantined_uses,
                    function.module_name.as_deref(),
                    function.package_name.as_deref(),
                    effects,
                    &access,
                ),
            ))
        })
        .collect()
}

fn collect_function_body_effects(
    function: &Function,
    context: &FunctionEffectContext<'_>,
) -> Vec<String> {
    #[cfg(test)]
    effect_inference_counters::record_function_body_collection();
    // Start from written effects, not the previous inferred union. Argument
    // admission can change when a callback's effects become known; retaining
    // the old union would keep invocation effects from a rejected call forever.
    let key = (
        function.package_name.clone(),
        function.module_name.clone(),
        function.name.clone().unwrap_or_default(),
    );
    let mut inferred = context
        .declared_function_effects
        .get(&key)
        .cloned()
        .unwrap_or_default();
    visit_function_body_expressions(
        function,
        context,
        true,
        |expr, expr_context, handled_effects, expected| {
            let before = inferred.len();
            collect_expr_effects(expr, expected, expr_context, &mut inferred);
            if !handled_effects.is_empty() {
                let retained = inferred
                    .drain(before..)
                    .filter(|effect| !handled_effects.contains(effect))
                    .collect::<Vec<_>>();
                inferred.extend(retained);
            }
        },
    );
    inferred
}

fn function_effect_dependencies(
    function: &Function,
    context: &FunctionEffectContext<'_>,
) -> BTreeSet<EffectDependencyNode> {
    let mut dependencies = BTreeSet::new();
    visit_function_body_expressions(function, context, false, |expr, expr_context, _, _| {
        collect_expr_effect_dependencies(expr, expr_context, &mut dependencies);
    });
    dependencies
}

pub(crate) fn canonical_user_effect_label(
    segments: &[String],
    uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    effects: &[EffectSignature],
    companion_effect_access_targets: &BTreeMap<String, CompanionAccessTarget>,
) -> Option<String> {
    user_effect_signature_for_path(
        segments,
        uses,
        current_module,
        current_package,
        effects,
        companion_effect_access_targets,
    )
    .map(|effect| effect.qualified_name.clone())
}

pub(super) fn user_effect_signature_for_path<'a>(
    segments: &[String],
    uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    effects: &'a [EffectSignature],
    companion_effect_access_targets: &BTreeMap<String, CompanionAccessTarget>,
) -> Option<&'a EffectSignature> {
    match segments {
        [name] => effects.iter().find(|effect| {
            effect.name == *name
                && effect.module_name.as_deref() == current_module
                && effect.package_name.as_deref() == current_package
        }),
        [_, .., name] => {
            let use_decl = imported_use_for_path_in_owner(
                uses,
                &segments[..segments.len() - 1],
                current_module,
                current_package,
            )?;
            effects.iter().find(|effect| {
                effect.name == *name
                    && effect.module_name.as_deref() == Some(use_decl.name.as_str())
                    && effect.package_name == use_decl.resolved_target().package
                    && imported_effect_is_visible(
                        use_decl,
                        current_module,
                        use_decl.name.as_str(),
                        effect.visibility,
                        companion_effect_access_targets,
                    )
            })
        }
        _ => None,
    }
}

pub(super) fn quarantined_public_user_effect_label(
    segments: &[String],
    quarantined_uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    effects: &[EffectSignature],
) -> Option<String> {
    let [_, .., name] = segments else {
        return None;
    };
    let use_decl = imported_use_for_path_in_owner(
        quarantined_uses,
        &segments[..segments.len() - 1],
        current_module,
        current_package,
    )?;
    let mut matches = effects.iter().filter(|effect| {
        effect.name == *name
            && effect.module_name.as_deref() == Some(use_decl.name.as_str())
            && effect.package_name == use_decl.resolved_target().package
            && effect.visibility == Visibility::Public
    });
    let first = matches.next()?;
    matches
        .next()
        .is_none()
        .then(|| first.qualified_name.clone())
}

pub(crate) fn imported_effect_is_visible(
    use_decl: &UseDecl,
    current_module: Option<&str>,
    target_module: &str,
    visibility: Visibility,
    companion_effect_access_targets: &BTreeMap<String, CompanionAccessTarget>,
) -> bool {
    visibility == Visibility::Public
        || (use_decl.package.is_none()
            && current_module.is_some_and(|current_module| {
                (use_decl.importing_package.as_deref() == Some(veln_stdlib::PACKAGE_NAME)
                    && target_module.starts_with("std::"))
                    || companion_effect_access_targets
                        .get(current_module)
                        .is_some_and(|access| access.target_module == target_module)
            }))
}
