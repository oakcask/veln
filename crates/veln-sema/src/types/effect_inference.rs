mod effect_labels;
pub(super) use effect_labels::{canonical_declared_effects, user_effect_signature_for_path};
pub(crate) use effect_labels::{canonical_user_effect_label, imported_effect_is_visible};

mod body_traversal;
mod comparison_release;
pub(super) use comparison_release::{
    ReleaseChecks, ReleaseProbe, admission_groups, removal_components,
};
mod cyclic_admission;
pub(super) use cyclic_admission::remove_comparison;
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
use dependency_graph::{EffectDependencyGraph, effect_dependency_graph};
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

// Effect growth is monotone until a contextual argument rejects an invocation.
// Only a removal can make an orbit possible.
#[derive(Clone, Copy, Default)]
struct EffectChange {
    changed: bool,
    removed: bool,
}

fn effect_change(previous: &[String], inferred: &[String]) -> EffectChange {
    EffectChange {
        changed: !same_effect_set(previous, inferred),
        removed: previous.iter().any(|effect| !inferred.contains(effect)),
    }
}

#[derive(Clone, Copy)]
struct FunctionEffectContext<'a> {
    in_defer: bool,
    http2_argument_calls: Option<&'a CheckedHttp2ArgumentCalls>,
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
            http2_argument_calls: self.http2_argument_calls,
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
            http2_argument_calls: None,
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

#[allow(clippy::too_many_arguments)]
pub(super) fn infer_function_and_private_handler_effects(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    user_effects: &[EffectSignature],
    handlers: &mut [HandlerSignature],
    prepared_adts: Option<Arc<AdtRegistry>>,
    value_environment: &TypeEnvironment,
    explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    observations: Option<Arc<std::sync::Mutex<call_query_facts::EffectArgumentObservations>>>,
) -> Arc<crate::call_resolution::generic::ExplicitCallTypes> {
    let mut inference = EffectInference::new(
        module,
        functions,
        user_effects,
        handlers,
        prepared_adts,
        value_environment,
        explicit_calls,
    );
    inference.outer_observations = observations;
    inference.run()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn callable_comparison_snapshot(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    user_effects: &[EffectSignature],
    handlers: &mut [HandlerSignature],
    prepared_adts: Option<Arc<AdtRegistry>>,
    value_environment: &TypeEnvironment,
    explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
) -> call_query_facts::EffectArgumentObservations {
    let mut inference = EffectInference::new(
        module,
        functions,
        user_effects,
        handlers,
        prepared_adts,
        value_environment,
        explicit_calls,
    );
    let observer = Arc::new(std::sync::Mutex::new(
        call_query_facts::EffectArgumentObservations::default(),
    ));
    inference.observe_component_arguments(observer.clone());
    let nodes = inference.graph.ordered_nodes.clone();
    inference.raw_comparison_snapshot(&nodes, &observer)
}

// Prepare the dependency-to-user relation once for coupled release. Private
// constraint invalidation adds reverse edges for resettable slots separately.
#[allow(clippy::too_many_arguments)]
pub(super) fn callable_replay_dependencies(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    user_effects: &[EffectSignature],
    handlers: &mut [HandlerSignature],
    prepared_adts: Option<Arc<AdtRegistry>>,
    value_environment: &TypeEnvironment,
    explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
) -> Option<BTreeMap<EffectFunctionKey, BTreeSet<EffectFunctionKey>>> {
    let inference = EffectInference::new(
        module,
        functions,
        user_effects,
        handlers,
        prepared_adts,
        value_environment,
        explicit_calls,
    );
    let mut dependencies = BTreeMap::<_, BTreeSet<_>>::new();
    for node in inference.graph.ordered_nodes {
        let EffectDependencyNode::Function(key) = node else {
            return None;
        };
        dependencies.entry(key).or_default();
    }
    for (dependency, users) in inference.graph.dependents {
        let EffectDependencyNode::Function(dependency) = dependency else {
            return None;
        };
        for user in users {
            let EffectDependencyNode::Function(user) = user else {
                return None;
            };
            dependencies
                .entry(dependency.clone())
                .or_default()
                .insert(user);
        }
    }
    Some(dependencies)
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
    explicit_calls: Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    argument_types: std::cell::OnceCell<CheckedEffectArgumentTypes>,
    outer_observations: Option<Arc<std::sync::Mutex<call_query_facts::EffectArgumentObservations>>>,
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
        Self {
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
            graph: EffectDependencyGraph::new(),
            functions,
            function_lookup,
            explicit_calls: explicit_calls.clone(),
            argument_types: std::cell::OnceCell::new(),
            outer_observations: None,
            user_effects,
            handlers,
        }
        .with_dependency_graph()
    }

    fn with_dependency_graph(mut self) -> Self {
        let graph = effect_dependency_graph(self.module, &self.function_context());
        self.graph = graph;
        self
    }

    fn run(mut self) -> Arc<crate::call_resolution::generic::ExplicitCallTypes> {
        // Edges point from dependencies to their users. Process components in
        // that order so a provisional failure in an upstream component cannot
        // be mistaken for a negative feedback cycle in a downstream one.
        if let Some(observations) = &self.outer_observations {
            self.observe_component_arguments(observations.clone());
        }
        for component in self.graph.components() {
            let recursive = component.len() > 1
                || self
                    .graph
                    .dependents
                    .get(&component[0])
                    .is_some_and(|nodes| nodes.contains(&component[0]));
            if recursive {
                self.solve_recursive_component(&component);
            } else {
                self.evaluate_node(&component[0], false);
            }
        }
        self.explicit_calls
    }

    fn evaluate_node(
        &mut self,
        node: &EffectDependencyNode,
        is_reevaluation: bool,
    ) -> Option<EffectChange> {
        if is_reevaluation {
            #[cfg(test)]
            effect_inference_counters::record_changed_reevaluation();
        }
        let inferred = self.collect_node_effects(node)?;
        Some(self.publish_node_effects(node, inferred))
    }

    fn collect_node_effects(&self, node: &EffectDependencyNode) -> Option<Vec<String>> {
        match node {
            EffectDependencyNode::Function(key) => Some(collect_function_body_effects(
                self.function_ast_by_key.get(key)?,
                &self.function_context(),
            )),
            EffectDependencyNode::PrivateHandler(key) => {
                let index = *self.handler_index.get(key)?;
                Some(collect_private_handler_effects(
                    &self.handlers[index],
                    &HandlerEffectContext {
                        module: self.module,
                        adts: &self.adts,
                        value_environment: &self.value_environment,
                        uses: &self.uses,
                        user_effects: self.user_effects,
                        functions: self.functions,
                        function_lookup: &self.function_lookup,
                        explicit_calls: &self.explicit_calls,
                        argument_types: &self.argument_types,
                        effects_by_function: &self.effects_by_function,
                        declared_function_effects: &self.declared_function_effects,
                        handlers: self.handlers,
                        companion_access_targets: &self.clause_companion_access_targets,
                        companion_effect_access_targets: &self.companion_effect_access_targets,
                    },
                ))
            }
        }
    }

    fn publish_node_effects(
        &mut self,
        node: &EffectDependencyNode,
        inferred: Vec<String>,
    ) -> EffectChange {
        let change = effect_change(self.node_effects(node), &inferred);
        if change.changed {
            match node {
                EffectDependencyNode::Function(key) => self.update_function_effects(key, inferred),
                EffectDependencyNode::PrivateHandler(key) => {
                    self.handlers[self.handler_index[key]].effects = inferred;
                }
            }
        }
        change
    }

    fn function_context(&self) -> FunctionEffectContext<'_> {
        FunctionEffectContext {
            in_defer: false,
            http2_argument_calls: None,
            uses: &self.uses,
            adts: &self.adts,
            value_environment: &self.value_environment,
            functions: self.functions,
            function_lookup: &self.function_lookup,
            explicit_calls: &self.explicit_calls,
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
                canonical_declared_effects(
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

// Effect order is presentation, not a new fixed-point state. Retain the first
// stable presentation instead of oscillating on a permutation around a cycle.
pub(super) fn same_effect_set(left: &[String], right: &[String]) -> bool {
    left == right || (left.len() == right.len() && left.iter().all(|effect| right.contains(effect)))
}
