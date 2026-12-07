use super::*;

mod dependencies;
use dependencies::Dependencies;
use veln_ast::{BodyLine, BodyLineKind, Expr, ExprKind, Pattern, PatternKind};

impl TypeEnvironment {
    pub(super) fn index_recursive_groups(&mut self, module: &SurfaceModule) {
        self.explicit_generic_declarations = module
            .functions
            .iter()
            .filter(|function| {
                !function.type_binders.is_empty()
                    && function.effect_binder.is_none()
                    && function.return_type.is_some()
                    && function
                        .params
                        .iter()
                        .all(|param| param.ty.is_some() && !param.is_variadic)
            })
            .map(source_function_publication_key)
            .collect();
        if self.explicit_generic_declarations.is_empty() {
            return;
        }
        let handler_functions = self.recursive_handler_functions(module);
        let functions = module
            .functions
            .iter()
            .chain(&handler_functions)
            .collect::<Vec<_>>();
        let graph = self.recursive_dependency_graph(&functions, module.functions.len());
        self.record_recursive_components(&functions, &graph);
    }

    fn recursive_handler_functions(&self, module: &SurfaceModule) -> Vec<Function> {
        module
            .handlers
            .iter()
            .flat_map(|handler| {
                self.user_effect_path_in_owner(
                    &handler.effect,
                    handler.module_name.as_deref(),
                    handler.package_name.as_deref(),
                )
                .into_iter()
                .flat_map(move |effect| {
                    handler.operation_clauses.iter().filter_map(move |clause| {
                        let operation = effect
                            .operations
                            .iter()
                            .find(|op| Some(op.name.as_str()) == clause.operation.as_deref())?;
                        Some(crate::lowering::lower_handler_clause_function(
                            handler, clause, operation,
                        ))
                    })
                })
            })
            .collect()
    }

    fn record_recursive_components(&mut self, functions: &[&Function], graph: &[Vec<usize>]) {
        for (group, members) in crate::graph::strongly_connected_index_components(graph)
            .into_iter()
            .enumerate()
        {
            if members.len() > 1
                || members
                    .first()
                    .is_some_and(|index| graph[*index].contains(index))
            {
                for member in members {
                    self.recursive_groups
                        .insert(source_function_publication_key(functions[member]), group);
                }
            }
        }
    }

    fn recursive_dependency_graph(
        &self,
        functions: &[&Function],
        ordinary_count: usize,
    ) -> Vec<Vec<usize>> {
        let targets = self.recursive_dependency_targets(functions, ordinary_count);
        let mut dependencies = Dependencies::new(functions.len(), targets);
        for (index, function) in functions.iter().enumerate() {
            let mut collector = Collector {
                environment: self,
                function,
                dependencies: &mut dependencies,
                caller: index,
                bindings: function
                    .params
                    .iter()
                    .map(|param| param.name.clone())
                    .collect(),
            };
            collector.contracts();
            collector.body(&function.body, 0);
        }
        dependencies.finish()
    }

    fn recursive_dependency_targets(
        &self,
        functions: &[&Function],
        ordinary_count: usize,
    ) -> HashMap<String, usize> {
        // Build once per environment, not by searching the graph at every call.
        let positions = functions
            .iter()
            .enumerate()
            .map(|(index, function)| (source_function_publication_key(function), index))
            .collect::<HashMap<_, _>>();
        let mut targets = self
            .functions
            .iter()
            .filter_map(|function| {
                Some((
                    function.target_name.clone(),
                    *positions.get(&function_publication_key(function))?,
                ))
            })
            .collect::<HashMap<_, _>>();
        for (index, function) in functions.iter().enumerate().skip(ordinary_count) {
            targets.insert(
                crate::types::signatures::synthetic_handler_clause_function_target_from_name(
                    function.module_name.as_deref(),
                    function.package_name.as_deref(),
                    function.name.as_deref().unwrap_or_default(),
                ),
                index,
            );
        }
        targets
    }

    pub(crate) fn supports_explicit_generic_call(&self, function: &FunctionSignature) -> bool {
        self.explicit_generic_declarations
            .contains(&function_publication_key(function))
    }

    pub(crate) fn same_recursive_group(
        &self,
        caller: &Function,
        callee: &FunctionSignature,
    ) -> bool {
        self.recursive_groups
            .get(&source_function_publication_key(caller))
            .zip(self.recursive_groups.get(&function_publication_key(callee)))
            .is_some_and(|(caller, callee)| caller == callee)
    }
}

struct Collector<'a> {
    environment: &'a TypeEnvironment,
    function: &'a Function,
    dependencies: &'a mut Dependencies,
    caller: usize,
    bindings: HashSet<String>,
}

impl Collector<'_> {
    fn contracts(&mut self) {
        // Contracts execute in parameter scope, before any body-local bindings.
        // Only an ensure contract also sees the named result binding.
        for contract in &self.function.contracts {
            let result = self
                .function
                .return_binding
                .as_ref()
                .filter(|_| contract.kind == veln_ast::ContractKind::Ensure);
            let introduced = result.filter(|result| self.bindings.insert(result.name.clone()));
            for (callee, _) in &contract.call_callee_spans {
                let segments = callee.split("::").map(str::to_string).collect::<Vec<_>>();
                self.name_path(&segments, 0);
            }
            for name in crate::contracts::referenced_names(&contract.text) {
                self.name_path(&[name], 0);
            }
            for call in crate::contracts::contract_calls(&contract.text) {
                for argument in call.args {
                    let segments = argument.split("::").map(str::to_string).collect::<Vec<_>>();
                    if segments.len() > 1
                        && segments.iter().all(|segment| {
                            !segment.is_empty()
                                && segment
                                    .bytes()
                                    .all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
                        })
                    {
                        self.name_path(&segments, 0);
                    }
                }
            }
            if let Some(result) = introduced {
                self.bindings.remove(&result.name);
            }
        }
    }

    fn name_path(&mut self, segments: &[String], scope: usize) {
        // Function values also form dependency edges; lexical bindings do not.
        if matches!(segments, [name] if self.bindings.contains(name))
            || (self.function.callsite.is_some()
                && matches!(segments, [name] if name == "callsite"))
        {
            return;
        }
        let function = match segments {
            [name] => self
                .environment
                .unqualified_function_in_owner(
                    name,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                )
                .found(),
            _ => self.environment.function_path_in_owner(
                segments,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            ),
        };
        if let Some(function) = function
            && let Some(index) = self.dependencies.targets.get(&function.target_name)
        {
            self.dependencies.dependency(self.caller, *index, scope);
        }
    }

    fn body(&mut self, body: &[BodyLine], scope: usize) {
        let mut introduced = Vec::new();
        for line in body {
            match &line.kind {
                BodyLineKind::Let { pattern, expr, .. } => {
                    self.expr(expr, scope);
                    self.pattern(pattern, &mut introduced);
                }
                BodyLineKind::Expr { expr } => self.expr(expr, scope),
                BodyLineKind::Defer { body, .. } => self.body(body, scope),
            }
        }
        for name in introduced {
            self.bindings.remove(&name);
        }
    }

    fn pattern(&mut self, pattern: &Pattern, introduced: &mut Vec<String>) {
        match &pattern.kind {
            PatternKind::Binding(name) => {
                if self.bindings.insert(name.clone()) {
                    introduced.push(name.clone());
                }
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    self.pattern(&field.pattern, introduced);
                }
            }
            PatternKind::Constructor { args, .. } => {
                for arg in args {
                    self.pattern(arg, introduced);
                }
            }
            _ => {}
        }
    }

    fn expr(&mut self, expr: &Expr, scope: usize) {
        match &expr.kind {
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
                self.body(body, scope)
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee, scope);
                for arm in arms {
                    let mut introduced = Vec::new();
                    self.pattern(&arm.pattern, &mut introduced);
                    self.expr(&arm.expr, scope);
                    for name in introduced {
                        self.bindings.remove(&name);
                    }
                }
            }
            ExprKind::Handle { body, entries } => {
                let mut selected = scope;
                for entry in entries {
                    for arg in &entry.args {
                        self.expr(arg, selected);
                    }
                    if let HandlerPathResolution::Found(handler) =
                        self.environment.handler_path_in_owner(
                            &entry.handler,
                            self.function.module_name.as_deref(),
                            self.function.package_name.as_deref(),
                        )
                    {
                        selected = self.dependencies.handler_scope(selected, handler);
                    }
                }
                self.expr(body, selected);
            }
            ExprKind::Perform {
                effect,
                operation,
                args,
                ..
            } => {
                for arg in args {
                    self.expr(arg, scope);
                }
                if let Some(effect) = self.environment.user_effect_path_in_owner(
                    effect,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                ) {
                    self.dependencies.operation(
                        self.caller,
                        effect.qualified_name.clone(),
                        operation.clone(),
                        scope,
                    );
                }
            }
            ExprKind::NamePath { segments, .. } => self.name_path(segments, scope),
            _ => expr.for_each_child(&mut |child| self.expr(child, scope)),
        }
    }
}
