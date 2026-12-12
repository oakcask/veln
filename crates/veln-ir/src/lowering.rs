use veln_ast::NodeId;
use veln_core::{
    CompleteProgram, CoreCallTarget, CoreCallbackTarget, CoreExpr, CoreExprKind,
    CoreSchemaRefinementPlan, CoreSchemaRefinementPlanNode, CoreStmt, CoreStmtKind,
};

use crate::{
    IrCallTarget, IrCallbackTarget, IrCleanupRegion, IrContract, IrDeferredBlock,
    IrDeferredCapture, IrDictEntry, IrExpr, IrExprKind, IrFunction, IrHandlerApplication,
    IrHandlerProvider, IrMatchArm, IrModuleValueDecl, IrParam, IrPattern, IrPatternField,
    IrPatternKind, IrRecordField, IrSchemaRefinementField, IrSchemaRefinementPayload,
    IrSchemaRefinementPlan, IrSchemaRefinementPlanNode, IrSchemaRefinementValidationSpec,
    IrSchemaRefinementVariant, IrStmt, IrStmtKind, TypedProgram,
};

mod constant_folding;

use constant_folding::fold_expression_kind;

#[derive(Clone, Copy)]
enum ExpressionLowering {
    ExecutableBody,
    ModuleInitializer,
}

impl ExpressionLowering {
    fn folds_closed_scalars(self) -> bool {
        matches!(self, Self::ExecutableBody)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IrLowerError {
    UnresolvedCallTarget { node_id: NodeId, symbol: String },
    ValueCallMissingCallsite { node_id: NodeId, symbol: String },
    MissingExpression { node_id: NodeId },
    Hole { node_id: NodeId },
}

/// Lower only a validated complete core snapshot.
///
/// ```compile_fail
/// fn skip_completion(program: &veln_core::CheckedProgram) {
///     let _ = veln_ir::lower_checked_core(program);
/// }
/// ```
pub fn lower_checked_core(program: &CompleteProgram<'_>) -> Result<TypedProgram, IrLowerError> {
    let program = program.as_checked();

    let functions = program
        .functions
        .iter()
        .map(lower_function)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(TypedProgram {
        functions,
        schema_decoders: Vec::new(),
        schema_refinement_validators: program
            .schema_refinement_validators
            .iter()
            .map(|spec| IrSchemaRefinementValidationSpec {
                schema_name: spec.schema_name.clone(),
                declaration_name: spec.declaration_name.clone(),
                plan: lower_schema_refinement_plan(&spec.plan),
            })
            .collect(),
        module_values: program
            .module_values
            .iter()
            .map(|declaration| {
                Ok(IrModuleValueDecl {
                    node_id: declaration.node_id,
                    identity: declaration.identity.clone(),
                    annotation: declaration.annotation.clone(),
                    ty: declaration.ty.clone(),
                    visibility: declaration.visibility,
                    initializer: lower_module_initializer(&declaration.initializer)?,
                    span: declaration.span.clone(),
                })
            })
            .collect::<Result<Vec<_>, IrLowerError>>()?,
    })
}

fn lower_schema_refinement_plan(plan: &CoreSchemaRefinementPlan) -> IrSchemaRefinementPlan {
    IrSchemaRefinementPlan {
        root: plan.root,
        nodes: plan
            .nodes
            .iter()
            .map(|node| match node {
                CoreSchemaRefinementPlanNode::Variant(expected_variants) => {
                    IrSchemaRefinementPlanNode::Variant(crate::IrSchemaVariantRefinement {
                        expected_variants: expected_variants.clone(),
                    })
                }
                CoreSchemaRefinementPlanNode::Adt {
                    expected_variants,
                    variants,
                } => IrSchemaRefinementPlanNode::Adt {
                    expected_variants: expected_variants.clone(),
                    variants: variants
                        .iter()
                        .map(|variant| IrSchemaRefinementVariant {
                            name: variant.name.clone(),
                            payloads: variant
                                .payloads
                                .iter()
                                .map(|payload| IrSchemaRefinementPayload {
                                    index: payload.index,
                                    path_segment: payload.path_segment.clone(),
                                    plan: payload.plan,
                                })
                                .collect(),
                        })
                        .collect(),
                },
                CoreSchemaRefinementPlanNode::Record(fields) => IrSchemaRefinementPlanNode::Record(
                    fields
                        .iter()
                        .map(|field| IrSchemaRefinementField {
                            name: field.name.clone(),
                            plan: field.plan,
                        })
                        .collect(),
                ),
                CoreSchemaRefinementPlanNode::Option(payload) => {
                    IrSchemaRefinementPlanNode::Option(*payload)
                }
                CoreSchemaRefinementPlanNode::Result { ok, err } => {
                    IrSchemaRefinementPlanNode::Result { ok: *ok, err: *err }
                }
                CoreSchemaRefinementPlanNode::List(payload) => {
                    IrSchemaRefinementPlanNode::List(*payload)
                }
                CoreSchemaRefinementPlanNode::Vec(payload) => {
                    IrSchemaRefinementPlanNode::Vec(*payload)
                }
                CoreSchemaRefinementPlanNode::Dict(payload) => {
                    IrSchemaRefinementPlanNode::Dict(*payload)
                }
            })
            .collect(),
    }
}

fn lower_function(function: &veln_core::CoreFunction) -> Result<IrFunction, IrLowerError> {
    Ok(IrFunction {
        node_id: function.node_id,
        name: function.name.clone(),
        visibility: function.visibility,
        params: function
            .params
            .iter()
            .map(|param| IrParam {
                node_id: param.node_id,
                name: param.name.clone(),
                ty: param.ty.clone(),
            })
            .collect(),
        return_binding: function.return_binding.clone(),
        return_type: function.return_type.clone(),
        effects: function.effects.clone(),
        callsite: function.callsite,
        contracts: function
            .contracts
            .iter()
            .map(|contract| IrContract {
                node_id: contract.node_id,
                kind: contract.kind,
                predicate: contract.predicate.clone(),
                float_literals: contract
                    .float_literals
                    .iter()
                    .map(|literal| (literal.spelling.clone(), literal.bits))
                    .collect(),
                remainder_spans: contract.remainder_spans.clone(),
                callsite_calls: contract
                    .callsite_calls
                    .iter()
                    .map(|call| (call.callee.clone(), call.clone()))
                    .collect(),
                obligation_status: contract.obligation_status,
                span: contract.span.clone(),
            })
            .collect(),
        body: IrCleanupRegion::new(
            function
                .body
                .iter()
                .map(lower_stmt)
                .collect::<Result<Vec<_>, _>>()?,
        ),
    })
}

fn lower_stmt(stmt: &CoreStmt) -> Result<IrStmt, IrLowerError> {
    lower_stmt_with(stmt, ExpressionLowering::ExecutableBody)
}

fn lower_stmt_with(stmt: &CoreStmt, lowering: ExpressionLowering) -> Result<IrStmt, IrLowerError> {
    Ok(IrStmt {
        node_id: stmt.node_id,
        kind: match &stmt.kind {
            CoreStmtKind::Let { name, ty, expr } => IrStmtKind::Let {
                name: name.clone(),
                ty: ty.clone(),
                value: lower_expr_with(expr, lowering)?,
            },
            CoreStmtKind::Expr { expr } => IrStmtKind::Expr {
                value: lower_expr_with(expr, lowering)?,
            },
            CoreStmtKind::Return { expr } => IrStmtKind::Return {
                value: lower_expr_with(expr, lowering)?,
            },
            CoreStmtKind::Defer(block) => IrStmtKind::Defer(IrDeferredBlock {
                captures: block
                    .captures
                    .iter()
                    .map(|capture| IrDeferredCapture {
                        name: capture.name.clone(),
                        ty: capture.ty.clone(),
                    })
                    .collect(),
                body: block
                    .body
                    .iter()
                    .map(|statement| lower_stmt_with(statement, lowering))
                    .collect::<Result<Vec<_>, _>>()?,
            }),
        },
    })
}

#[cfg(test)]
fn lower_expr(expr: &CoreExpr) -> Result<IrExpr, IrLowerError> {
    lower_expr_with(expr, ExpressionLowering::ExecutableBody)
}

fn lower_module_initializer(expr: &CoreExpr) -> Result<IrExpr, IrLowerError> {
    lower_expr_with(expr, ExpressionLowering::ModuleInitializer)
}

fn lower_expr_with(expr: &CoreExpr, lowering: ExpressionLowering) -> Result<IrExpr, IrLowerError> {
    let kind = lower_expr_kind(expr, lowering)?;
    Ok(IrExpr {
        node_id: expr.node_id,
        ty: expr.ty.clone(),
        span: expr.span.clone(),
        kind: if lowering.folds_closed_scalars() {
            fold_expression_kind(&expr.ty, kind)
        } else {
            kind
        },
    })
}

fn lower_expr_kind(
    expr: &CoreExpr,
    lowering: ExpressionLowering,
) -> Result<IrExprKind, IrLowerError> {
    if let Some(kind) = lower_blocked_expr(expr)? {
        return Ok(kind);
    }
    if let Some(kind) = lower_scalar_expr(expr) {
        return Ok(kind);
    }
    if let Some(kind) = lower_wrapper_expr(expr, lowering)? {
        return Ok(kind);
    }
    if let Some(kind) = lower_constructor_expr(expr, lowering)? {
        return Ok(kind);
    }
    if let Some(kind) = lower_invocation_expr(expr, lowering)? {
        return Ok(kind);
    }
    if let Some(kind) = lower_effect_expr(expr, lowering)? {
        return Ok(kind);
    }
    if let Some(kind) = lower_access_expr(expr, lowering)? {
        return Ok(kind);
    }
    if let Some(kind) = lower_collection_expr(expr, lowering)? {
        return Ok(kind);
    }
    lower_operator_expr(expr, lowering)
}

fn lower_blocked_expr(expr: &CoreExpr) -> Result<Option<IrExprKind>, IrLowerError> {
    match &expr.kind {
        CoreExprKind::Missing => Err(IrLowerError::MissingExpression {
            node_id: expr.node_id,
        }),
        CoreExprKind::Hole { .. } => Err(IrLowerError::Hole {
            node_id: expr.node_id,
        }),
        _ => Ok(None),
    }
}

fn lower_scalar_expr(expr: &CoreExpr) -> Option<IrExprKind> {
    match &expr.kind {
        CoreExprKind::Local(name) => Some(IrExprKind::Local(name.clone())),
        CoreExprKind::ModuleValue(identity) => Some(IrExprKind::ModuleValue(identity.clone())),
        CoreExprKind::BoolLiteral(value) => Some(IrExprKind::BoolLiteral(*value)),
        CoreExprKind::StringLiteral(value) => Some(IrExprKind::StringLiteral(value.clone())),
        CoreExprKind::IntLiteral(value) => Some(IrExprKind::IntLiteral(value.clone())),
        CoreExprKind::IntConstant(value) => Some(IrExprKind::IntConstant(*value)),
        CoreExprKind::FloatLiteral(value) => Some(IrExprKind::FloatLiteral(*value)),
        CoreExprKind::Unit => Some(IrExprKind::Unit),
        CoreExprKind::FunctionValue { name, callsite } => Some(IrExprKind::FunctionValue {
            name: name.clone(),
            callsite: *callsite,
        }),
        CoreExprKind::OptionNone => Some(IrExprKind::OptionNone),
        CoreExprKind::ListNil => Some(IrExprKind::ListNil),
        _ => None,
    }
}

fn lower_wrapper_expr(
    expr: &CoreExpr,
    lowering: ExpressionLowering,
) -> Result<Option<IrExprKind>, IrLowerError> {
    match &expr.kind {
        CoreExprKind::ResultOk(value) => {
            lower_unary_expr(value, lowering, IrExprKind::ResultOk).map(Some)
        }
        CoreExprKind::ResultErr(value) => {
            lower_unary_expr(value, lowering, IrExprKind::ResultErr).map(Some)
        }
        CoreExprKind::OptionSome(value) => {
            lower_unary_expr(value, lowering, IrExprKind::OptionSome).map(Some)
        }
        CoreExprKind::Try(value) => lower_unary_expr(value, lowering, IrExprKind::Try).map(Some),
        _ => Ok(None),
    }
}

fn lower_constructor_expr(
    expr: &CoreExpr,
    lowering: ExpressionLowering,
) -> Result<Option<IrExprKind>, IrLowerError> {
    match &expr.kind {
        CoreExprKind::ListCons { head, tail } => Ok(Some(IrExprKind::ListCons {
            head: Box::new(lower_expr_with(head, lowering)?),
            tail: Box::new(lower_expr_with(tail, lowering)?),
        })),
        CoreExprKind::AdtVariant { name, payloads } => Ok(Some(IrExprKind::AdtVariant {
            name: name.clone(),
            payloads: lower_exprs(payloads, lowering)?,
        })),
        _ => Ok(None),
    }
}

fn lower_invocation_expr(
    expr: &CoreExpr,
    lowering: ExpressionLowering,
) -> Result<Option<IrExprKind>, IrLowerError> {
    match &expr.kind {
        CoreExprKind::Call { target, args } => {
            lower_call_expr(expr.node_id, target, args, lowering).map(Some)
        }
        _ => Ok(None),
    }
}

fn lower_effect_expr(
    expr: &CoreExpr,
    lowering: ExpressionLowering,
) -> Result<Option<IrExprKind>, IrLowerError> {
    match &expr.kind {
        CoreExprKind::Perform {
            effect,
            operation,
            args,
        } => Ok(Some(IrExprKind::Perform {
            effect: effect.clone(),
            operation: operation.clone(),
            args: lower_exprs(args, lowering)?,
        })),
        CoreExprKind::Handle { entries, body } => Ok(Some(IrExprKind::Handle {
            entries: entries
                .iter()
                .map(|entry| {
                    Ok(IrHandlerApplication {
                        effect: entry.effect.clone(),
                        providers: entry
                            .providers
                            .iter()
                            .map(|provider| IrHandlerProvider {
                                operation: provider.operation.clone(),
                                function: provider.function.clone(),
                            })
                            .collect(),
                        context_args: lower_exprs(&entry.context_args, lowering)?,
                    })
                })
                .collect::<Result<Vec<_>, IrLowerError>>()?,
            body: Box::new(lower_expr_with(body, lowering)?),
        })),
        _ => Ok(None),
    }
}

fn lower_access_expr(
    expr: &CoreExpr,
    lowering: ExpressionLowering,
) -> Result<Option<IrExprKind>, IrLowerError> {
    match &expr.kind {
        CoreExprKind::FieldAccess { base, field } => Ok(Some(IrExprKind::FieldAccess {
            base: Box::new(lower_expr_with(base, lowering)?),
            field: field.clone(),
        })),
        _ => Ok(None),
    }
}

fn lower_collection_expr(
    expr: &CoreExpr,
    lowering: ExpressionLowering,
) -> Result<Option<IrExprKind>, IrLowerError> {
    match &expr.kind {
        CoreExprKind::Record(fields) => lower_record_expr(fields, lowering).map(Some),
        CoreExprKind::Dict(entries) => lower_dict_expr(entries, lowering).map(Some),
        CoreExprKind::List(items) => Ok(Some(IrExprKind::List(lower_exprs(items, lowering)?))),
        CoreExprKind::Match { scrutinee, arms } => {
            lower_match_expr(scrutinee, arms, lowering).map(Some)
        }
        CoreExprKind::CleanupRegion { region } => Ok(Some(IrExprKind::CleanupRegion {
            region: IrCleanupRegion::new(
                region
                    .iter()
                    .map(|statement| lower_stmt_with(statement, lowering))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
        })),
        _ => Ok(None),
    }
}

fn lower_operator_expr(
    expr: &CoreExpr,
    lowering: ExpressionLowering,
) -> Result<IrExprKind, IrLowerError> {
    match &expr.kind {
        CoreExprKind::Prefix { op, expr } => Ok(IrExprKind::Prefix {
            op: *op,
            expr: Box::new(lower_expr_with(expr, lowering)?),
        }),
        CoreExprKind::Binary { op, left, right } => Ok(IrExprKind::Binary {
            op: *op,
            left: Box::new(lower_expr_with(left, lowering)?),
            right: Box::new(lower_expr_with(right, lowering)?),
        }),
        _ => unreachable!("core expression variant should be handled before operator lowering"),
    }
}

fn lower_unary_expr(
    expr: &CoreExpr,
    lowering: ExpressionLowering,
    build: impl FnOnce(Box<IrExpr>) -> IrExprKind,
) -> Result<IrExprKind, IrLowerError> {
    Ok(build(Box::new(lower_expr_with(expr, lowering)?)))
}

fn lower_call_expr(
    node_id: NodeId,
    target: &veln_core::CoreCallTarget,
    args: &[CoreExpr],
    lowering: ExpressionLowering,
) -> Result<IrExprKind, IrLowerError> {
    Ok(IrExprKind::Call {
        target: lower_call_target(node_id, target, lowering)?,
        args: lower_exprs(args, lowering)?,
    })
}

fn lower_exprs(
    exprs: &[CoreExpr],
    lowering: ExpressionLowering,
) -> Result<Vec<IrExpr>, IrLowerError> {
    exprs
        .iter()
        .map(|expr| lower_expr_with(expr, lowering))
        .collect()
}

fn lower_record_expr(
    fields: &[veln_core::CoreRecordField],
    lowering: ExpressionLowering,
) -> Result<IrExprKind, IrLowerError> {
    Ok(IrExprKind::Record(
        fields
            .iter()
            .map(|field| {
                Ok(IrRecordField {
                    node_id: field.node_id,
                    name: field.name.clone(),
                    value: lower_expr_with(&field.expr, lowering)?,
                })
            })
            .collect::<Result<Vec<_>, IrLowerError>>()?,
    ))
}

fn lower_dict_expr(
    entries: &[veln_core::CoreDictEntry],
    lowering: ExpressionLowering,
) -> Result<IrExprKind, IrLowerError> {
    Ok(IrExprKind::Dict(
        entries
            .iter()
            .map(|entry| {
                Ok(IrDictEntry {
                    node_id: entry.node_id,
                    key: lower_expr_with(&entry.key, lowering)?,
                    value: lower_expr_with(&entry.value, lowering)?,
                })
            })
            .collect::<Result<Vec<_>, IrLowerError>>()?,
    ))
}

fn lower_match_expr(
    scrutinee: &CoreExpr,
    arms: &[veln_core::CoreMatchArm],
    lowering: ExpressionLowering,
) -> Result<IrExprKind, IrLowerError> {
    Ok(IrExprKind::Match {
        scrutinee: Box::new(lower_expr_with(scrutinee, lowering)?),
        arms: arms
            .iter()
            .map(|arm| {
                Ok(IrMatchArm {
                    node_id: arm.node_id,
                    pattern: lower_pattern(&arm.pattern),
                    value: lower_expr_with(&arm.expr, lowering)?,
                })
            })
            .collect::<Result<Vec<_>, IrLowerError>>()?,
    })
}

fn lower_pattern(pattern: &veln_core::CorePattern) -> IrPattern {
    IrPattern {
        node_id: pattern.node_id,
        kind: match &pattern.kind {
            veln_core::CorePatternKind::Wildcard => IrPatternKind::Wildcard,
            veln_core::CorePatternKind::Binding(name) => IrPatternKind::Binding(name.clone()),
            veln_core::CorePatternKind::StringLiteral(value) => {
                IrPatternKind::StringLiteral(value.clone())
            }
            veln_core::CorePatternKind::IntLiteral(value) => {
                IrPatternKind::IntLiteral(value.clone())
            }
            veln_core::CorePatternKind::FloatLiteral(value) => IrPatternKind::FloatLiteral(*value),
            veln_core::CorePatternKind::BoolLiteral(value) => IrPatternKind::BoolLiteral(*value),
            veln_core::CorePatternKind::Unit => IrPatternKind::Unit,
            veln_core::CorePatternKind::Record(fields) => IrPatternKind::Record(
                fields
                    .iter()
                    .map(|field| IrPatternField {
                        node_id: field.node_id,
                        name: field.name.clone(),
                        pattern: lower_pattern(&field.pattern),
                    })
                    .collect(),
            ),
            veln_core::CorePatternKind::Constructor { name, args } => IrPatternKind::Constructor {
                name: name.clone(),
                args: args.iter().map(lower_pattern).collect(),
            },
        },
    }
}

fn lower_call_target(
    node_id: NodeId,
    target: &CoreCallTarget,
    lowering: ExpressionLowering,
) -> Result<IrCallTarget, IrLowerError> {
    if let Some(target) = lower_schema_call_target(target) {
        return Ok(target);
    }
    if let Some(target) = lower_named_call_target(target) {
        return Ok(target);
    }
    lower_contextual_call_target(node_id, target, lowering)
}

fn lower_schema_call_target(target: &CoreCallTarget) -> Option<IrCallTarget> {
    match target {
        CoreCallTarget::SchemaDecode(name) => Some(IrCallTarget::SchemaDecode(name.clone())),
        CoreCallTarget::SchemaDecodeStep(name) => {
            Some(IrCallTarget::SchemaDecodeStep(name.clone()))
        }
        CoreCallTarget::SchemaNeutralDecode(name) => {
            Some(IrCallTarget::SchemaNeutralDecode(name.clone()))
        }
        CoreCallTarget::SchemaNeutralEncode(name) => {
            Some(IrCallTarget::SchemaNeutralEncode(name.clone()))
        }
        CoreCallTarget::SchemaEncode(name) => Some(IrCallTarget::SchemaEncode(name.clone())),
        CoreCallTarget::SchemaEncodeStep(name) => {
            Some(IrCallTarget::SchemaEncodeStep(name.clone()))
        }
        CoreCallTarget::SchemaValidate(name) => Some(IrCallTarget::SchemaValidate(name.clone())),
        CoreCallTarget::SchemaRefinementValidate(name) => {
            Some(IrCallTarget::SchemaRefinementValidate(name.clone()))
        }
        _ => None,
    }
}

fn lower_named_call_target(target: &CoreCallTarget) -> Option<IrCallTarget> {
    match target {
        CoreCallTarget::Function(name) => Some(IrCallTarget::Function(name.clone())),
        CoreCallTarget::StdioBuiltin(name) => Some(IrCallTarget::StdioBuiltin(name.clone())),
        CoreCallTarget::ConcurrencyBuiltin(name) => {
            Some(IrCallTarget::ConcurrencyBuiltin(name.clone()))
        }
        CoreCallTarget::StandardLibraryBuiltin(name) => {
            Some(IrCallTarget::StandardLibraryBuiltin(name.clone()))
        }
        CoreCallTarget::PreludeBuiltin(name) => Some(IrCallTarget::PreludeBuiltin(name.clone())),
        _ => None,
    }
}

fn lower_contextual_call_target(
    node_id: NodeId,
    target: &CoreCallTarget,
    lowering: ExpressionLowering,
) -> Result<IrCallTarget, IrLowerError> {
    match target {
        CoreCallTarget::CallbackBoundary { target, callsite } => {
            Ok(IrCallTarget::CallbackBoundary {
                target: lower_callback_target(target),
                callsite: lower_callsite_expr(callsite, lowering)?,
            })
        }
        CoreCallTarget::CallsiteValue { name, callsite } => Ok(IrCallTarget::CallsiteValue {
            name: name.clone(),
            callsite: lower_callsite_expr(callsite, lowering)?,
        }),
        CoreCallTarget::Value(symbol) => Err(IrLowerError::ValueCallMissingCallsite {
            node_id,
            symbol: symbol.clone(),
        }),
        CoreCallTarget::Unresolved(symbol) => Err(IrLowerError::UnresolvedCallTarget {
            node_id,
            symbol: symbol.clone(),
        }),
        _ => unreachable!("schema and named call targets are lowered before this fallback"),
    }
}

fn lower_callback_target(target: &CoreCallbackTarget) -> IrCallbackTarget {
    match target {
        CoreCallbackTarget::Function(name) => IrCallbackTarget::Function(name.clone()),
        CoreCallbackTarget::ConcurrencyBuiltin(name) => {
            IrCallbackTarget::ConcurrencyBuiltin(name.clone())
        }
        CoreCallbackTarget::StandardLibraryBuiltin(name) => {
            IrCallbackTarget::StandardLibraryBuiltin(name.clone())
        }
        CoreCallbackTarget::PreludeBuiltin(name) => IrCallbackTarget::PreludeBuiltin(name.clone()),
    }
}

fn lower_callsite_expr(
    callsite: &CoreExpr,
    lowering: ExpressionLowering,
) -> Result<Box<IrExpr>, IrLowerError> {
    Ok(Box::new(lower_expr_with(callsite, lowering)?))
}

#[cfg(test)]
#[path = "lowering/tests.rs"]
mod tests;
