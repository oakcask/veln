use super::*;
use crate::semantic_model::GroundArguments;

use crate::types::call_query_facts::ExplicitCallSite;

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

// Mirror the body's annotation reader, not resolved-substitution acceptance.
// Synthetic dependency-owned bodies have already validated annotation owners.
fn explicit_arguments_recoverable(
    expr: &Expr,
    caller: &Function,
    environment: &TypeEnvironment,
    type_parameters: &TypeParameterIdentityContext<'_>,
    annotation_owner_prevalidated: bool,
) -> Option<Vec<Type>> {
    let ExprKind::TypeApply {
        type_args,
        type_arg_paths,
        type_arg_refinements,
        ..
    } = &expr.kind
    else {
        return None;
    };
    type_args
        .iter()
        .zip(type_arg_paths)
        .zip(type_arg_refinements)
        .map(|((argument, paths), refinements)| {
            let ty = parse_type_annotation(argument).ok()?;
            if !annotation_owner_prevalidated
                && (crate::analysis::annotation_has_unavailable_refinement_identity_with_context(
                    refinements,
                    paths,
                    caller.module_name.as_deref(),
                    environment,
                    type_parameters,
                ) || environment
                    .recovered_variant_refinement_annotation_error(
                        paths,
                        caller.module_name.as_deref(),
                    )
                    .is_some()
                    || environment
                        .variant_refinement_annotation_error(&ty, caller.module_name.as_deref())
                        .is_some())
            {
                return None;
            }
            let ty = recover_explicit_annotation_type(&ty, caller, environment, type_parameters);
            Some(
                environment.canonicalize_type_annotation_in_owner_with_context(
                    ty,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                    type_parameters,
                ),
            )
        })
        .collect()
}

// Unresolved names reject an instance, not the surrounding written structure.
// Preserve known fields/constructors and caller-owned binders without treating
// a nominal recovery spelling as a resolved type or an inference solution.
fn recover_explicit_annotation_type(
    ty: &Type,
    caller: &Function,
    environment: &TypeEnvironment,
    type_parameters: &TypeParameterIdentityContext<'_>,
) -> Type {
    if let Type::Named { name, args, .. } | Type::VariantRefinement { name, args, .. } = ty
        && !(args.is_empty() && type_parameters.identity(name).is_some())
        && !environment.annotation_type_path_is_resolved_in_owner(
            name,
            args.len(),
            caller.module_name.as_deref(),
            caller.package_name.as_deref(),
        )
    {
        return Type::Unknown;
    }
    ty.map_structure(
        &mut |child| recover_explicit_annotation_type(child, caller, environment, type_parameters),
        &mut |alternatives| {
            alternatives
                .iter()
                .map(|(name, args, reason)| {
                    (
                        name.clone(),
                        args.iter()
                            .map(|arg| {
                                recover_explicit_annotation_type(
                                    arg,
                                    caller,
                                    environment,
                                    type_parameters,
                                )
                            })
                            .collect(),
                        reason.clone(),
                    )
                })
                .collect()
        },
    )
}

impl ExplicitCallTypes {
    pub(crate) fn new(
        module: &veln_ast::SurfaceModule,
        functions: &[FunctionSignature],
        environment: &TypeEnvironment,
    ) -> Self {
        let aliases = crate::types::public_aliases::function_alias_declarations_with_target_filter(
            module,
            functions,
            environment.function_alias_publication_filter(module, functions),
        );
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
            annotation_effects: std::sync::Arc::new(environment.annotation_effect_declarations()),
            inferred_declarations: inferred_declarations(functions, environment),
            recursive_callers: environment.recursive_generic_callers(module),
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
                false,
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
                            caller.package_name.is_some(),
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

    #[cfg(test)]
    pub(crate) fn has_recoverable_arguments(
        &self,
        callee: &Expr,
        module: Option<&str>,
        package: Option<&str>,
    ) -> bool {
        self.recoverable_arguments
            .contains_key(&ExplicitCallSite::new(callee, module, package))
    }

    // Parameter checking follows target, annotation and recursive-group gates.
    // These recovery types never certify a complete ordinary or row instance.
    pub(crate) fn recovery_arguments(
        &self,
        callee: &Expr,
        function: &FunctionSignature,
        module: Option<&str>,
        package: Option<&str>,
        caller: Option<&crate::semantic_model::FunctionKey>,
    ) -> Option<&[Type]> {
        if !self.supports_scheme(function) {
            return None;
        }
        let arguments = self
            .recoverable_arguments
            .get(&ExplicitCallSite::new(callee, module, package))?;
        (arguments.len() == function.type_parameters.len()
            && self.recursive_arguments_accepted(caller, function, arguments))
        .then_some(arguments)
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

    pub(crate) fn recursive_arguments_accepted(
        &self,
        caller: Option<&crate::semantic_model::FunctionKey>,
        function: &FunctionSignature,
        arguments: &[Type],
    ) -> bool {
        self.recursive_argument_types_accepted(caller, function, arguments.iter())
    }

    fn recursive_ground_arguments_accepted(
        &self,
        caller: Option<&crate::semantic_model::FunctionKey>,
        function: &FunctionSignature,
        arguments: &GroundArguments,
    ) -> bool {
        self.recursive_argument_types_accepted(caller, function, arguments.iter())
    }

    fn recursive_argument_types_accepted<'a>(
        &self,
        caller: Option<&crate::semantic_model::FunctionKey>,
        function: &FunctionSignature,
        arguments: impl Iterator<Item = &'a Type>,
    ) -> bool {
        let Some(caller) = caller.and_then(|caller| self.recursive_callers.get(caller)) else {
            return true;
        };
        let declaration = function.declaration();
        let callee = self.recursive_callers.get(&(
            declaration.package_name.clone(),
            declaration.module_name.clone(),
            declaration.name.clone(),
        ));
        !callee.is_some_and(|callee| callee.group == caller.group)
            || changing_recursive_argument_iter(arguments, &caller.parameters).is_none()
    }

    pub(crate) fn restrict_recursive_progress(
        &self,
        caller: Option<&crate::semantic_model::FunctionKey>,
        function: &FunctionSignature,
        progress: &mut InstanceProgress,
    ) {
        if !self.recursive_arguments_accepted(caller, function, &progress.ordinary_arguments) {
            progress.admission = InstanceAdmission::ShapeOnly;
        }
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
        caller: Option<&crate::semantic_model::FunctionKey>,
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
        let mut instance = explicit_instance_from_arguments(
            function,
            arguments.iter(),
            self.joint_binder(function),
        );
        instance.recursive_instance_accepted =
            self.recursive_ground_arguments_accepted(caller, function, arguments);
        ExplicitCallType::try_from(instance).ok()
    }

    fn body(
        &mut self,
        body: &[veln_ast::BodyLine],
        caller: &Function,
        environment: &TypeEnvironment,
        signatures: &HashMap<(Option<&str>, Option<&str>, &str), &FunctionSignature>,
        type_parameters: &TypeParameterIdentityContext<'_>,
        annotation_owner_prevalidated: bool,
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
                                caller,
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
                    self.expr(
                        expr,
                        caller,
                        environment,
                        signatures,
                        type_parameters,
                        annotation_owner_prevalidated,
                    )
                }
                veln_ast::BodyLineKind::Expr { expr } => self.expr(
                    expr,
                    caller,
                    environment,
                    signatures,
                    type_parameters,
                    annotation_owner_prevalidated,
                ),
                veln_ast::BodyLineKind::Defer { body, .. } => self.body(
                    body,
                    caller,
                    environment,
                    signatures,
                    type_parameters,
                    annotation_owner_prevalidated,
                ),
            }
        }
    }

    // Direct declaration admission is independent of argument recovery and
    // recursive syntax traversal; local schemes retain their own arguments.
    fn record_direct_instance(
        &mut self,
        expr: &Expr,
        caller: &Function,
        environment: &TypeEnvironment,
        signatures: &HashMap<(Option<&str>, Option<&str>, &str), &FunctionSignature>,
        arguments: &GroundArguments,
    ) {
        if let Some(declaration) = explicit_function(expr, caller, environment)
            && let Some(function) = signatures.get(&(
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
                declaration.name.as_str(),
            ))
            && accepts_complete_explicit_instance(function, arguments.len(), environment)
        {
            let mut instance = explicit_instance_from_arguments(
                function,
                arguments.iter(),
                environment
                    .explicit_generic_effect_binder(function)
                    .map(|binder| binder.name.as_str()),
            );
            let caller_key = caller.name.as_ref().map(|name| {
                (
                    caller.package_name.clone(),
                    caller.module_name.clone(),
                    name.clone(),
                )
            });
            instance.recursive_instance_accepted =
                self.recursive_ground_arguments_accepted(caller_key.as_ref(), function, arguments);
            let Ok(instance) = ExplicitCallType::try_from(instance) else {
                return;
            };
            self.calls.insert(
                ExplicitCallSite::new(
                    expr,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                ),
                instance,
            );
        }
    }

    fn expr(
        &mut self,
        expr: &Expr,
        caller: &Function,
        environment: &TypeEnvironment,
        signatures: &HashMap<(Option<&str>, Option<&str>, &str), &FunctionSignature>,
        type_parameters: &TypeParameterIdentityContext<'_>,
        annotation_owner_prevalidated: bool,
    ) {
        let arguments = explicit_arguments(expr, caller, environment)
            .and_then(|types| GroundArguments::try_from(types).ok());
        if let Some(recovered) = explicit_arguments_recoverable(
            expr,
            caller,
            environment,
            type_parameters,
            annotation_owner_prevalidated,
        ) {
            // Body recovery parses annotations before checking parameters. A
            // missing ordinary name may retain a recovery type; an invalid annotation
            // or unavailable refinement instead checks arguments independently.
            // Record that distinction once, matching the synthetic body's
            // prevalidation policy, without publishing resolved substitutions.
            self.recoverable_arguments.insert(
                ExplicitCallSite::new(
                    expr,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                ),
                recovered,
            );
        }
        if let Some(arguments) = &arguments {
            self.record_direct_instance(expr, caller, environment, signatures, arguments);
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
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => self.body(
                body,
                caller,
                environment,
                signatures,
                type_parameters,
                annotation_owner_prevalidated,
            ),
            _ => expr.for_each_child(&mut |child| {
                self.expr(
                    child,
                    caller,
                    environment,
                    signatures,
                    type_parameters,
                    annotation_owner_prevalidated,
                )
            }),
        }
    }
}
