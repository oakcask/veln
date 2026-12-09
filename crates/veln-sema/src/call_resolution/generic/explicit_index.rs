use super::*;

// Immutable declaration/owner facts available before private signature and effect
// inference. Building this index does not recursively construct a TypeEnvironment.
#[derive(Clone, Default)]
pub(crate) struct ExplicitCallTypes {
    calls: HashMap<ExplicitCallSite, ExplicitCallType>,
    arguments: HashMap<ExplicitCallSite, Vec<Type>>,
    // The same immutable owner-validation snapshot feeds private type queries
    // and both effect collectors. Recovery types never stand in for this fact.
    pub(crate) local_annotations: std::sync::Arc<crate::types::LocalAnnotationAcceptance>,
    inferred_declarations: std::collections::HashSet<crate::semantic_model::FunctionKey>,
    joint_schemes: HashMap<crate::semantic_model::FunctionKey, String>,
}

// Source paths are package-relative, not globally unique. Use caller ownership
// for both insertion and lookup; a callee target cannot distinguish instances.
#[derive(Clone, PartialEq, Eq, Hash)]
struct ExplicitCallSite {
    package: Option<String>,
    module: Option<String>,
    file: veln_source::SourcePath,
    offset: usize,
}

impl ExplicitCallSite {
    fn new(callee: &Expr, module: Option<&str>, package: Option<&str>) -> Self {
        Self {
            package: package.map(str::to_owned),
            module: module.map(str::to_owned),
            file: callee.span.file.clone(),
            offset: callee.span.start.offset,
        }
    }
}

#[derive(Clone)]
pub(crate) struct ExplicitCallType {
    pub(crate) target_name: String,
    pub(crate) params: TypeArgs,
    pub(crate) result: Type,
    pub(crate) call_bound_row: Option<String>,
}

fn joint_scheme_binders(
    functions: &[FunctionSignature],
    environment: &TypeEnvironment,
) -> HashMap<crate::semantic_model::FunctionKey, String> {
    functions
        .iter()
        .filter_map(|function| {
            if function.type_parameters.is_empty() || !in_local_scheme_scope(function, environment)
            {
                return None;
            }
            let binder = environment.explicit_generic_effect_binder(function)?;
            Some((
                (
                    function.package_name.clone(),
                    function.module_name.clone(),
                    function.name.clone(),
                ),
                binder.name.clone(),
            ))
        })
        .collect()
}

fn inferred_declarations(
    functions: &[FunctionSignature],
    environment: &TypeEnvironment,
) -> std::collections::HashSet<crate::semantic_model::FunctionKey> {
    functions
        .iter()
        .filter(|function| {
            !function.type_parameters.is_empty() && in_direct_scope(function, environment)
        })
        .map(|function| {
            (
                function.package_name.clone(),
                function.module_name.clone(),
                function.name.clone(),
            )
        })
        .collect()
}

impl ExplicitCallTypes {
    pub(crate) fn new(
        module: &veln_ast::SurfaceModule,
        functions: &[FunctionSignature],
        environment: &TypeEnvironment,
    ) -> Self {
        let aliases = crate::types::public_aliases::function_alias_signatures(module, functions);
        let with_aliases;
        let functions = if aliases.is_empty() {
            functions
        } else {
            with_aliases = functions.iter().cloned().chain(aliases).collect::<Vec<_>>();
            &with_aliases
        };
        Self::from_signatures(module, functions, environment)
    }

    pub(super) fn from_signatures(
        module: &veln_ast::SurfaceModule,
        functions: &[FunctionSignature],
        environment: &TypeEnvironment,
    ) -> Self {
        let signatures = functions
            .iter()
            .map(|function| {
                (
                    (
                        function.package_name.as_deref(),
                        function.module_name.as_deref(),
                        function.name.as_str(),
                    ),
                    function,
                )
            })
            .collect::<HashMap<_, _>>();
        let mut index = Self {
            inferred_declarations: inferred_declarations(functions, environment),
            joint_schemes: joint_scheme_binders(functions, environment),
            ..Self::default()
        };
        for caller in &module.functions {
            let type_parameters = TypeParameterIdentityContext::for_function(caller);
            index.body(
                &caller.body,
                caller,
                environment,
                &signatures,
                &type_parameters,
            );
        }
        for handler in &module.handlers {
            if let Some(effect) = environment.user_effect_path_in_owner(
                &handler.effect,
                handler.module_name.as_deref(),
                handler.package_name.as_deref(),
            ) {
                for clause in &handler.operation_clauses {
                    if let Some(operation) = effect.operations.iter().find(|operation| {
                        Some(operation.name.as_str()) == clause.operation.as_deref()
                    }) {
                        let caller = crate::lowering::lower_handler_clause_function(
                            handler, clause, operation,
                        );
                        let type_parameters = TypeParameterIdentityContext::for_function(&caller);
                        index.body(
                            &caller.body,
                            &caller,
                            environment,
                            &signatures,
                            &type_parameters,
                        );
                    }
                }
            }
        }
        index
    }

    pub(crate) fn local_annotation_accepted(
        &self,
        span: &veln_source::SourceSpan,
        module: Option<&str>,
        package: Option<&str>,
    ) -> Option<bool> {
        self.local_annotations.get(span, module, package)
    }

    pub(crate) fn supports_inference(&self, function: &FunctionSignature) -> bool {
        self.inferred_declarations.contains(&(
            function.package_name.clone(),
            function.module_name.clone(),
            function.name.clone(),
        ))
    }

    pub(crate) fn supports_scheme(&self, function: &FunctionSignature) -> bool {
        self.supports_inference(function) || self.joint_binder(function).is_some()
    }

    fn joint_binder(&self, function: &FunctionSignature) -> Option<&str> {
        self.joint_schemes
            .get(&(
                function.package_name.clone(),
                function.module_name.clone(),
                function.name.clone(),
            ))
            .map(String::as_str)
    }

    pub(crate) fn get(
        &self,
        callee: &Expr,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&ExplicitCallType> {
        self.calls.get(&ExplicitCallSite::new(
            callee,
            current_module,
            current_package,
        ))
    }

    pub(crate) fn scheme_instance(
        &self,
        callee: &Expr,
        function: &FunctionSignature,
        module: Option<&str>,
        package: Option<&str>,
    ) -> Option<ExplicitCallType> {
        if !self.supports_scheme(function) {
            return None;
        }
        let arguments = self
            .arguments
            .get(&ExplicitCallSite::new(callee, module, package))?;
        if arguments.len() != function.type_parameters.len() {
            return None;
        }
        Some(explicit_instance_with_row(
            function,
            arguments,
            self.joint_binder(function),
        ))
    }

    fn body(
        &mut self,
        body: &[veln_ast::BodyLine],
        caller: &Function,
        environment: &TypeEnvironment,
        signatures: &HashMap<(Option<&str>, Option<&str>, &str), &FunctionSignature>,
        type_parameters: &TypeParameterIdentityContext<'_>,
    ) {
        for line in body {
            match &line.kind {
                veln_ast::BodyLineKind::Let {
                    annotation,
                    annotation_structure,
                    expr,
                    ..
                } => {
                    if let Some(annotation) = annotation {
                        let accepted = parse_type_annotation(annotation).is_ok_and(|ty| {
                            environment.annotation_is_accepted(
                                &ty,
                                &annotation_structure.variant_refinements,
                                &annotation_structure.paths,
                                caller.module_name.as_deref(),
                                caller.package_name.as_deref(),
                                type_parameters,
                            )
                        });
                        std::sync::Arc::make_mut(&mut self.local_annotations).insert(
                            &line.span,
                            caller.module_name.as_deref(),
                            caller.package_name.as_deref(),
                            accepted,
                        );
                    }
                    self.expr(expr, caller, environment, signatures, type_parameters)
                }
                veln_ast::BodyLineKind::Expr { expr } => {
                    self.expr(expr, caller, environment, signatures, type_parameters)
                }
                veln_ast::BodyLineKind::Defer { body, .. } => {
                    self.body(body, caller, environment, signatures, type_parameters)
                }
            }
        }
    }

    fn expr(
        &mut self,
        expr: &Expr,
        caller: &Function,
        environment: &TypeEnvironment,
        signatures: &HashMap<(Option<&str>, Option<&str>, &str), &FunctionSignature>,
        type_parameters: &TypeParameterIdentityContext<'_>,
    ) {
        let arguments = explicit_arguments(expr, caller, environment);
        if let Some(arguments) = &arguments
            && let Some(declaration) = explicit_function(expr, caller, environment)
            && let Some(function) = signatures.get(&(
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
                declaration.name.as_str(),
            ))
            && accepts_complete_explicit_instance(function, arguments.len(), environment)
        {
            self.calls.insert(
                ExplicitCallSite::new(
                    expr,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                ),
                explicit_instance(function, arguments, environment),
            );
        }

        // Local schemes need resolved arguments even without a complete direct
        // declaration instance. Move the parsed vector only after borrowing it.
        if let Some(arguments) = arguments {
            self.arguments.insert(
                ExplicitCallSite::new(
                    expr,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                ),
                arguments,
            );
        }

        match &expr.kind {
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
                self.body(body, caller, environment, signatures, type_parameters)
            }
            _ => expr.for_each_child(&mut |child| {
                self.expr(child, caller, environment, signatures, type_parameters)
            }),
        }
    }
}
