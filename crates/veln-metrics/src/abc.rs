use super::*;

pub(super) fn abc_subject(
    source: &SourceFile,
    path: &str,
    function: &FunctionDecl,
) -> AbcSubjectMetric {
    let vector = abc_vector(function);
    let kind = match function.kind {
        FunctionKind::Function => AbcSubjectKind::Function,
        FunctionKind::Test => AbcSubjectKind::Test,
    };
    let name = function
        .name
        .clone()
        .unwrap_or_else(|| "<anonymous>".to_string());
    AbcSubjectMetric {
        identity: format!("{path}::{name}"),
        path: path.to_string(),
        name,
        kind,
        vector,
        magnitude: vector.magnitude(),
        contracts_included: false,
        generated: false,
        span: source.span(veln_source::TextRange::new(
            function.span.start.offset,
            function.span.end.offset,
        )),
    }
}

pub(super) fn is_generated_or_doctest_path(path: &str) -> bool {
    path.contains("#doctest-") || path.split('/').any(|segment| segment == "target")
}

pub(super) fn abc_vector(function: &FunctionDecl) -> AbcVector {
    let mut vector = AbcVector::default();
    count_body(&function.body, &mut vector);
    vector
}

fn count_body(body: &[BodyLine], vector: &mut AbcVector) {
    for line in body {
        match line {
            BodyLine::Let { expr, .. } => {
                vector.assignments += 1;
                count_expr(expr, vector);
            }
            BodyLine::Expr { expr, .. } => count_expr(expr, vector),
            BodyLine::Defer { body, .. } => count_body(body, vector),
        }
    }
}

pub(super) fn count_expr(expr: &Expr, vector: &mut AbcVector) {
    let contribution = expr_contribution(expr);
    vector.branches += contribution.branches;
    vector.conditionals += contribution.conditionals;
    count_expr_children(expr, vector);
}

#[derive(Clone, Copy, Default)]
struct ExprContribution {
    branches: usize,
    conditionals: usize,
}

fn expr_contribution(expr: &Expr) -> ExprContribution {
    match &expr.kind {
        ExprKind::Handle { entries, .. } => ExprContribution {
            branches: entries.len(),
            ..ExprContribution::default()
        },
        ExprKind::Call { .. }
        | ExprKind::Perform { .. }
        | ExprKind::SchemaDecode { .. }
        | ExprKind::SchemaEncode { .. } => ExprContribution {
            branches: 1,
            ..ExprContribution::default()
        },
        ExprKind::Try { .. } => ExprContribution {
            conditionals: 1,
            ..ExprContribution::default()
        },
        ExprKind::Match { arms, .. } => ExprContribution {
            conditionals: 1 + arms.len(),
            ..ExprContribution::default()
        },
        ExprKind::If {
            else_if_branches, ..
        } => ExprContribution {
            conditionals: 1 + else_if_branches.len(),
            ..ExprContribution::default()
        },
        ExprKind::Binary {
            op: BinaryOp::And | BinaryOp::Or,
            ..
        } => ExprContribution {
            conditionals: 1,
            ..ExprContribution::default()
        },
        _ => ExprContribution::default(),
    }
}

fn count_expr_children(expr: &Expr, vector: &mut AbcVector) {
    match &expr.kind {
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
            count_body(body, vector)
        }
        ExprKind::Handle { body, entries, .. } => {
            match body {
                veln_syntax::HandleBody::Expression(expr) => count_expr(expr, vector),
                veln_syntax::HandleBody::Block { body, .. } => count_body(body, vector),
            }
            for entry in entries {
                for arg in &entry.args {
                    count_expr(arg, vector);
                }
            }
        }
        _ => expr.for_each_child(&mut |child| count_expr(child, vector)),
    }
}

pub(super) fn compare_abc_subjects(
    left: &AbcSubjectMetric,
    right: &AbcSubjectMetric,
) -> std::cmp::Ordering {
    right
        .magnitude
        .partial_cmp(&left.magnitude)
        .unwrap_or(std::cmp::Ordering::Equal)
        .then_with(|| left.path.cmp(&right.path))
        .then_with(|| left.span.start.offset.cmp(&right.span.start.offset))
        .then_with(|| left.kind.as_str().cmp(right.kind.as_str()))
}

pub(super) fn compare_module_metrics(
    left: &ModuleMetric,
    right: &ModuleMetric,
) -> std::cmp::Ordering {
    right
        .dependency_pressure
        .cmp(&left.dependency_pressure)
        .then_with(|| right.fan_out.cmp(&left.fan_out))
        .then_with(|| right.fan_in.cmp(&left.fan_in))
        .then_with(|| left.module.cmp(&right.module))
}
