use veln_ast::{BodyLine, BodyLineKind, Function, FunctionKind, Visibility};
use veln_diagnostics::Diagnostic;

use super::admission::check_admitted_expr;
use super::visibility::public_named_type_diagnostics;
use crate::analysis::{
    FunctionChecker, VariantDiagnosticInterner, check_public_module_value_refinement_visibility,
    check_type_effect_labels,
};
use crate::semantic_model::Type;
#[cfg(feature = "typing-oracle")]
use crate::type_syntax::parse_type_annotation;
use crate::types::TypeEnvironment;

pub(super) fn append_module_value_diagnostics(
    value: &veln_ast::ModuleValueDecl,
    index: usize,
    environment: &TypeEnvironment,
    variant_diagnostics: &mut VariantDiagnosticInterner,
    expected: Option<&Type>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    check_admitted_expr(
        &value.initializer,
        value,
        environment,
        expected,
        diagnostics,
    );

    let synthetic = synthetic_module_value_function(value, index);
    diagnostics.extend(check_type_effect_labels(
        &value.annotation,
        &value.annotation_span,
        &synthetic,
        environment,
        "module_value_type",
    ));
    let mut checker =
        FunctionChecker::for_module_value_initializer(&synthetic, environment, variant_diagnostics);
    checker.check_body();
    diagnostics.append(&mut checker.diagnostics);
    diagnostics.extend(check_public_module_value_refinement_visibility(
        value,
        environment,
    ));
    diagnostics.extend(public_named_type_diagnostics(value, environment));
}

// Observe the scalar/record fragment and reads whose selected declaration is
// available in the finalized module publication environment.
#[cfg(feature = "typing-oracle")]
pub(crate) fn observe_initializer(
    value: &veln_ast::ModuleValueDecl,
    index: usize,
    environment: &TypeEnvironment,
    interner: &mut VariantDiagnosticInterner,
    observations: crate::typing_oracle::observations::Body,
) -> Option<crate::typing_oracle::observations::Initializer> {
    use crate::typing_oracle::observations::{Initializer, ObservedType};
    use veln_ast::{Expr, ExprKind};

    fn supported(expr: &Expr, value: &veln_ast::ModuleValueDecl, env: &TypeEnvironment) -> bool {
        use crate::types::signatures::ModuleValueLookup;
        match &expr.kind {
            ExprKind::StringLiteral(_)
            | ExprKind::IntLiteral(_)
            | ExprKind::FloatLiteral { .. }
            | ExprKind::BoolLiteral(_)
            | ExprKind::Unit => true,
            ExprKind::Record(fields) => fields
                .iter()
                .all(|field| supported(&field.expr, value, env)),
            ExprKind::NamePath { segments, .. } => matches!(
                env.module_value_path_in_owner(
                    segments,
                    value.module_name.as_deref(),
                    value.package_name.as_deref(),
                ),
                ModuleValueLookup::Available(_)
            ),
            ExprKind::Prefix {
                op: veln_ast::PrefixOp::Negate,
                expr,
            } => {
                matches!(
                    expr.kind,
                    ExprKind::IntLiteral(_) | ExprKind::FloatLiteral { .. }
                )
            }
            _ => false,
        }
    }

    if !supported(&value.initializer, value, environment) {
        return None;
    }
    let parsed = parse_type_annotation(&value.annotation).ok()?;
    if !annotation_is_closed(value, environment, true) {
        return None;
    }
    let expected = environment.canonicalize_type_annotation_in_owner(
        parsed,
        value.module_name.as_deref(),
        value.package_name.as_deref(),
    );
    let result = ObservedType::ground(&expected)?;
    let mut diagnostics = Vec::new();
    check_admitted_expr(
        &value.initializer,
        value,
        environment,
        Some(&expected),
        &mut diagnostics,
    );
    if !diagnostics.is_empty() {
        return None;
    }
    let synthetic = synthetic_module_value_function(value, index);
    let mut checker =
        FunctionChecker::for_module_value_initializer(&synthetic, environment, interner);
    checker.start_observation(observations);
    checker.check_body();
    let body = checker.finish_observation();
    Some(Initializer { result, body })
}

pub(super) fn annotation_is_closed(
    value: &veln_ast::ModuleValueDecl,
    environment: &TypeEnvironment,
    annotation_was_parsed: bool,
) -> bool {
    annotation_was_parsed
        && value.annotation_paths.iter().all(|path| {
            environment.annotation_type_path_is_resolved_in_owner(
                &path.segments.join("::"),
                path.type_argument_count,
                value.module_name.as_deref(),
                value.package_name.as_deref(),
            )
        })
}

fn synthetic_module_value_function(value: &veln_ast::ModuleValueDecl, index: usize) -> Function {
    Function {
        node_id: value.node_id,
        module_name: value.module_name.clone(),
        package_name: value.package_name.clone(),
        kind: FunctionKind::Function,
        visibility: Visibility::Private,
        name: Some(format!("__module_value_{index}")),
        type_binders: Vec::new(),
        effect_binder: None,
        params: Vec::new(),
        return_binding: None,
        return_type: Some(value.annotation.clone()),
        return_type_span: Some(value.annotation_span.clone()),
        return_type_paths: value.annotation_paths.clone(),
        return_type_refinements: value.annotation_refinements.clone(),
        effects: Some(Vec::new()),
        effect_spans: Some(Vec::new()),
        callsite: None,
        contracts: Vec::new(),
        body: vec![BodyLine {
            node_id: value.node_id,
            kind: BodyLineKind::Expr {
                expr: value.initializer.clone(),
            },
            span: value.initializer.span.clone(),
        }]
        .into(),
        span: value.span.clone(),
    }
}
