use veln_ast::NodeId;
use veln_source::SourceSpan;

use crate::{
    CheckedProgram, CoreBlocker, CoreCallTarget, CoreExpr, CoreExprKind, CoreReadiness, CoreStmt,
    CoreStmtKind, CoreType,
};

/// An immutable checked-core snapshot with complete readiness and no unknown types.
/// Construction checks readiness and every retained type position.
///
/// ```compile_fail
/// use veln_core::{CheckedProgram, CompleteProgram};
/// fn fabricate(program: &CheckedProgram) -> CompleteProgram<'_> {
///     CompleteProgram(program)
/// }
/// ```
///
/// ```compile_fail
/// use veln_core::CompleteProgram;
/// fn modify(complete: CompleteProgram<'_>) {
///     complete.as_checked().functions.clear();
/// }
/// ```
#[derive(Clone, Copy, Debug)]
pub struct CompleteProgram<'a>(&'a CheckedProgram);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreCompletionError {
    Blocked(Vec<CoreBlocker>),
    UnknownType { node_id: NodeId, span: SourceSpan },
}

impl<'a> CompleteProgram<'a> {
    pub fn as_checked(self) -> &'a CheckedProgram {
        self.0
    }
}

impl<'a> TryFrom<&'a CheckedProgram> for CompleteProgram<'a> {
    type Error = CoreCompletionError;

    fn try_from(program: &'a CheckedProgram) -> Result<Self, Self::Error> {
        if let CoreReadiness::Blocked(blockers) = &program.readiness {
            return Err(CoreCompletionError::Blocked(blockers.clone()));
        }
        #[cfg(test)]
        VALIDATION_WORK.set(0);
        let mut work = Vec::new();
        for function in &program.functions {
            work.push(Work::Type(
                function.node_id,
                &function.span,
                &function.return_type,
            ));
            for param in &function.params {
                work.push(Work::Type(param.node_id, &param.span, &param.ty));
            }
            work.extend(function.body.iter().map(Work::Stmt));
        }
        for effect in &program.effects {
            for operation in &effect.operations {
                work.push(Work::Type(
                    operation.node_id,
                    &operation.span,
                    &operation.return_type,
                ));
                work.extend(
                    operation
                        .params
                        .iter()
                        .map(|ty| Work::Type(operation.node_id, &operation.span, ty)),
                );
            }
        }
        for value in &program.module_values {
            work.push(Work::Type(value.node_id, &value.span, &value.ty));
            work.push(Work::Expr(&value.initializer));
        }
        while let Some(item) = work.pop() {
            #[cfg(test)]
            VALIDATION_WORK.set(VALIDATION_WORK.get() + 1);
            match item {
                Work::Type(node_id, span, ty) => match ty {
                    CoreType::Erased => {}
                    CoreType::Unknown => {
                        return Err(CoreCompletionError::UnknownType {
                            node_id,
                            span: span.clone(),
                        });
                    }
                    CoreType::Named { args, .. } => {
                        work.extend(args.iter().map(|ty| Work::Type(node_id, span, ty)))
                    }
                    CoreType::Record(fields) => {
                        work.extend(fields.iter().map(|(_, ty)| Work::Type(node_id, span, ty)))
                    }
                    CoreType::Function {
                        params,
                        variadic,
                        return_type,
                        ..
                    } => {
                        work.extend(params.iter().map(|ty| Work::Type(node_id, span, ty)));
                        work.extend(variadic.as_deref().map(|ty| Work::Type(node_id, span, ty)));
                        work.push(Work::Type(node_id, span, return_type));
                    }
                },
                Work::Stmt(stmt) => visit_stmt(stmt, &mut work),
                Work::Expr(expr) => visit_expr(expr, &mut work),
            }
        }
        Ok(Self(program))
    }
}

enum Work<'a> {
    Type(NodeId, &'a SourceSpan, &'a CoreType),
    Stmt(&'a CoreStmt),
    Expr(&'a CoreExpr),
}

fn visit_stmt<'a>(stmt: &'a CoreStmt, work: &mut Vec<Work<'a>>) {
    match &stmt.kind {
        CoreStmtKind::Let { ty, expr, .. } => {
            work.push(Work::Type(stmt.node_id, &stmt.span, ty));
            work.push(Work::Expr(expr));
        }
        CoreStmtKind::Expr { expr } | CoreStmtKind::Return { expr } => work.push(Work::Expr(expr)),
        CoreStmtKind::Defer(block) => {
            work.extend(
                block
                    .captures
                    .iter()
                    .map(|capture| Work::Type(stmt.node_id, &stmt.span, &capture.ty)),
            );
            work.extend(block.body.iter().map(Work::Stmt));
        }
    }
}

fn visit_expr<'a>(expr: &'a CoreExpr, work: &mut Vec<Work<'a>>) {
    work.push(Work::Type(expr.node_id, &expr.span, &expr.ty));
    match &expr.kind {
        CoreExprKind::ResultOk(value)
        | CoreExprKind::ResultErr(value)
        | CoreExprKind::OptionSome(value)
        | CoreExprKind::Try(value)
        | CoreExprKind::Prefix { expr: value, .. }
        | CoreExprKind::FieldAccess { base: value, .. } => work.push(Work::Expr(value)),
        CoreExprKind::ListCons { head, tail }
        | CoreExprKind::Binary {
            left: head,
            right: tail,
            ..
        } => {
            work.push(Work::Expr(head));
            work.push(Work::Expr(tail));
        }
        CoreExprKind::AdtVariant {
            payloads: items, ..
        }
        | CoreExprKind::List(items) => work.extend(items.iter().map(Work::Expr)),
        CoreExprKind::Call { target, args } => {
            work.extend(args.iter().map(Work::Expr));
            match target {
                CoreCallTarget::CallbackBoundary { callsite, .. }
                | CoreCallTarget::CallsiteValue { callsite, .. } => work.push(Work::Expr(callsite)),
                CoreCallTarget::Function(_)
                | CoreCallTarget::SchemaDecode(_)
                | CoreCallTarget::SchemaDecodeStep(_)
                | CoreCallTarget::SchemaNeutralDecode(_)
                | CoreCallTarget::SchemaNeutralEncode(_)
                | CoreCallTarget::SchemaEncode(_)
                | CoreCallTarget::SchemaEncodeStep(_)
                | CoreCallTarget::SchemaValidate(_)
                | CoreCallTarget::SchemaRefinementValidate(_)
                | CoreCallTarget::StdioBuiltin(_)
                | CoreCallTarget::ConcurrencyBuiltin(_)
                | CoreCallTarget::StandardLibraryBuiltin(_)
                | CoreCallTarget::PreludeBuiltin(_)
                | CoreCallTarget::Value(_)
                | CoreCallTarget::Unresolved(_) => {}
            }
        }
        CoreExprKind::Perform { args, .. } => work.extend(args.iter().map(Work::Expr)),
        CoreExprKind::Handle { entries, body } => {
            work.push(Work::Expr(body));
            for entry in entries {
                work.extend(entry.context_args.iter().map(Work::Expr));
            }
        }
        CoreExprKind::Record(fields) => {
            work.extend(fields.iter().map(|field| Work::Expr(&field.expr)))
        }
        CoreExprKind::Dict(entries) => {
            for entry in entries {
                work.push(Work::Expr(&entry.key));
                work.push(Work::Expr(&entry.value));
            }
        }
        CoreExprKind::Match { scrutinee, arms } => {
            work.push(Work::Expr(scrutinee));
            work.extend(arms.iter().map(|arm| Work::Expr(&arm.expr)));
        }
        CoreExprKind::CleanupRegion { region } => work.extend(region.iter().map(Work::Stmt)),
        CoreExprKind::Missing
        | CoreExprKind::Hole { .. }
        | CoreExprKind::Local(_)
        | CoreExprKind::ModuleValue(_)
        | CoreExprKind::BoolLiteral(_)
        | CoreExprKind::StringLiteral(_)
        | CoreExprKind::IntLiteral(_)
        | CoreExprKind::IntConstant(_)
        | CoreExprKind::FloatLiteral(_)
        | CoreExprKind::Unit
        | CoreExprKind::FunctionValue { .. }
        | CoreExprKind::OptionNone
        | CoreExprKind::ListNil => {}
    }
}

#[cfg(test)]
thread_local! {
    static VALIDATION_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests;
