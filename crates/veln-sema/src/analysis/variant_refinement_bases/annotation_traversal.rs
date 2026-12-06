use super::*;

pub(crate) fn check_variant_refinement_bases(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
) -> Vec<VariantRefinementBaseDiagnostic> {
    let mut diagnostics = Vec::new();

    collect_type_annotations(module, environment, &mut diagnostics);
    collect_effect_annotations(module, environment, &mut diagnostics);
    collect_schema_annotations(module, environment, &mut diagnostics);
    collect_unowned_module_value_annotations(module, environment, &mut diagnostics);
    collect_function_annotations(module, environment, &mut diagnostics);
    collect_handler_annotations(module, environment, &mut diagnostics);

    diagnostics
}

fn collect_unowned_module_value_annotations(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    for value in module
        .module_values
        .iter()
        .filter(|value| value.package_name.is_none())
    {
        collect_declaration_annotation(
            &value.annotation_refinements,
            &value.annotation_paths,
            value.module_name.as_deref(),
            environment,
            &[],
            value.node_id.display("module-value"),
            [value.node_id.display("module-value")],
            ParseDiagnosticLocation::type_annotation("module_value"),
            diagnostics,
        );
    }
}

fn collect_type_annotations(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    for decl in &module.types {
        for variant in &decl.variants {
            for field in &variant.fields {
                collect_declaration_annotation(
                    &field.ty_refinements,
                    &field.ty_paths,
                    decl.module_name.as_deref(),
                    environment,
                    &decl.params,
                    field.node_id.display("field"),
                    [
                        decl.node_id.display("type"),
                        variant.node_id.display("variant"),
                        field.node_id.display("field"),
                    ],
                    ParseDiagnosticLocation::type_annotation("type_variant"),
                    diagnostics,
                );
            }
        }
    }
}

fn collect_effect_annotations(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    for effect in &module.effects {
        for operation in &effect.operations {
            for param in &operation.params {
                collect_declaration_annotation(
                    &param.ty_refinements,
                    &param.ty_paths,
                    effect.module_name.as_deref(),
                    environment,
                    &[],
                    param.node_id.display("param"),
                    [
                        effect.node_id.display("effect"),
                        operation.node_id.display("operation"),
                        param.node_id.display("param"),
                    ],
                    ParseDiagnosticLocation::type_annotation("effect_operation"),
                    diagnostics,
                );
            }
            collect_declaration_annotation(
                &operation.return_type_refinements,
                &operation.return_type_paths,
                effect.module_name.as_deref(),
                environment,
                &[],
                operation.node_id.display("operation"),
                [
                    effect.node_id.display("effect"),
                    operation.node_id.display("operation"),
                ],
                ParseDiagnosticLocation::type_annotation("effect_operation"),
                diagnostics,
            );
        }
    }
}

fn collect_schema_annotations(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    for schema in &module.schemas {
        for field in &schema.fields {
            collect_declaration_annotation(
                &field.ty_refinements,
                &field.ty_paths,
                schema.module_name.as_deref(),
                environment,
                &[],
                field.node_id.display("schema-field"),
                [
                    schema.node_id.display("schema"),
                    field.node_id.display("schema-field"),
                ],
                ParseDiagnosticLocation::type_annotation("schema_field"),
                diagnostics,
            );
        }
    }
}

fn collect_function_annotations(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    for function in &module.functions {
        let type_parameters = TypeParameterIdentityContext::for_function(function);
        crate::pipeline::record_variant_refinement_annotation_work(1);
        for param in &function.params {
            crate::pipeline::record_variant_refinement_annotation_work(1);
            collect_annotation_with_context(
                &param.ty_refinements,
                &param.ty_paths,
                function.module_name.as_deref(),
                environment,
                &type_parameters,
                ParseDiagnosticLocation::type_annotation("function_parameters"),
                diagnostics,
            );
        }
        collect_annotation_with_context(
            &function.return_type_refinements,
            &function.return_type_paths,
            function.module_name.as_deref(),
            environment,
            &type_parameters,
            ParseDiagnosticLocation::type_annotation(match function.kind {
                FunctionKind::Function => "function_return",
                FunctionKind::Test => "test_return",
            }),
            diagnostics,
        );
        for line in &function.body {
            crate::pipeline::record_variant_refinement_annotation_work(1);
            collect_body_line(
                line,
                function.module_name.as_deref(),
                environment,
                &type_parameters,
                diagnostics,
            );
        }
    }
}

fn collect_handler_annotations(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    for handler in &module.handlers {
        for param in &handler.params {
            collect_declaration_annotation(
                &param.ty_refinements,
                &param.ty_paths,
                handler.module_name.as_deref(),
                environment,
                &[],
                param.node_id.display("param"),
                [
                    handler.node_id.display("handler"),
                    param.node_id.display("param"),
                ],
                ParseDiagnosticLocation::type_annotation("handler_parameters"),
                diagnostics,
            );
        }
        for clause in &handler.operation_clauses {
            for param in &clause.params {
                collect_declaration_annotation(
                    &param.ty_refinements,
                    &param.ty_paths,
                    handler.module_name.as_deref(),
                    environment,
                    &[],
                    param.node_id.display("param"),
                    [
                        handler.node_id.display("handler"),
                        clause.node_id.display("clause"),
                        param.node_id.display("param"),
                    ],
                    ParseDiagnosticLocation::type_annotation("handler_operation"),
                    diagnostics,
                );
            }
            collect_expr(
                &clause.body,
                handler.module_name.as_deref(),
                environment,
                "handler_operation_clause",
                &[],
                diagnostics,
            );
        }
    }
}

fn collect_body_line(
    line: &BodyLine,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameters: &TypeParameterIdentityContext<'_>,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    match &line.kind {
        BodyLineKind::Let {
            annotation_structure,
            expr,
            ..
        } => {
            collect_annotation_with_context(
                &annotation_structure.variant_refinements,
                &annotation_structure.paths,
                current_module,
                environment,
                type_parameters,
                ParseDiagnosticLocation::type_annotation("let_statement"),
                diagnostics,
            );
            collect_expr_with_context(
                expr,
                current_module,
                environment,
                "let_statement",
                type_parameters,
                diagnostics,
            );
        }
        BodyLineKind::Expr { expr } => {
            collect_expr_with_context(
                expr,
                current_module,
                environment,
                "expression_line",
                type_parameters,
                diagnostics,
            );
        }
        BodyLineKind::Defer { body, .. } => {
            for line in body {
                collect_body_line(
                    line,
                    current_module,
                    environment,
                    type_parameters,
                    diagnostics,
                );
            }
        }
    }
}

fn collect_expr(
    expr: &Expr,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    parser_context: &'static str,
    type_parameters: &[String],
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    let type_parameter_context = TypeParameterIdentityContext::new(type_parameters);
    collect_expr_with_context(
        expr,
        current_module,
        environment,
        parser_context,
        &type_parameter_context,
        diagnostics,
    );
}

fn collect_expr_with_context(
    expr: &Expr,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    parser_context: &'static str,
    type_parameters: &TypeParameterIdentityContext<'_>,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    if let ExprKind::TypeApply {
        type_arg_paths,
        type_arg_refinements,
        ..
    } = &expr.kind
    {
        for (refinements, paths) in type_arg_refinements.iter().zip(type_arg_paths) {
            collect_declaration_annotation_with_context(
                refinements,
                paths,
                current_module,
                environment,
                type_parameters,
                expr.node_id.display("expr"),
                [expr.node_id.display("expr")],
                ParseDiagnosticLocation::type_argument(parser_context),
                diagnostics,
            );
        }
    }
    if let ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } = &expr.kind {
        for line in body {
            collect_body_line(
                line,
                current_module,
                environment,
                type_parameters,
                diagnostics,
            );
        }
    } else {
        expr.for_each_child(&mut |child| {
            collect_expr_with_context(
                child,
                current_module,
                environment,
                parser_context,
                type_parameters,
                diagnostics,
            )
        });
    }
}
