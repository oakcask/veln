use super::*;

pub(crate) fn classify_tail_recursion(function: &IrFunction) -> TailRecursionEligibility {
    if has_runtime_return_contract(function) {
        return TailRecursionEligibility::RuntimeReturnContract;
    }
    let mut facts = TailRecursionFacts::default();
    let region_has_cleanup = function
        .body
        .iter()
        .any(|stmt| matches!(stmt.kind, IrStmtKind::Defer(_)));
    for stmt in &function.body {
        match &stmt.kind {
            IrStmtKind::Return { value } => {
                scan_expr_tail_recursion(value, &function.name, !region_has_cleanup, &mut facts);
            }
            _ => scan_stmt_tail_recursion(stmt, &function.name, &mut facts),
        }
    }
    if facts.has_indirect_value_call {
        return TailRecursionEligibility::IndirectValueCall;
    }
    if facts.has_non_tail_self_call {
        return TailRecursionEligibility::NonTailSelfCall;
    }
    if facts.has_tail_self_call {
        TailRecursionEligibility::Eligible
    } else {
        TailRecursionEligibility::NotRecursive
    }
}

fn has_runtime_return_contract(function: &IrFunction) -> bool {
    function.contracts.iter().any(|contract| {
        matches!(
            contract.kind,
            ContractKind::Ensure | ContractKind::Invariant
        ) && contract.obligation_status == ContractObligationStatus::RuntimeRequired
    })
}

#[derive(Default)]
struct TailRecursionFacts {
    has_tail_self_call: bool,
    has_non_tail_self_call: bool,
    has_indirect_value_call: bool,
}

fn scan_stmt_tail_recursion(stmt: &IrStmt, function: &str, facts: &mut TailRecursionFacts) {
    match &stmt.kind {
        IrStmtKind::Let { value, .. } | IrStmtKind::Expr { value } => {
            scan_expr_tail_recursion(value, function, false, facts);
        }
        IrStmtKind::Return { value } => scan_expr_tail_recursion(value, function, true, facts),
        IrStmtKind::Defer(block) => {
            for stmt in &block.body {
                scan_stmt_tail_recursion(stmt, function, facts);
            }
        }
    }
}

fn scan_expr_tail_recursion(
    expr: &IrExpr,
    function: &str,
    tail_position: bool,
    facts: &mut TailRecursionFacts,
) {
    match &expr.kind {
        IrExprKind::Call { target, args, .. } => {
            scan_call_tail_recursion(target, args, function, tail_position, facts);
        }
        IrExprKind::Match { scrutinee, arms } => {
            scan_expr_tail_recursion(scrutinee, function, false, facts);
            for arm in arms {
                scan_expr_tail_recursion(&arm.value, function, tail_position, facts);
            }
        }
        IrExprKind::Perform { args, .. } => {
            scan_non_tail_exprs(args, function, facts);
        }
        IrExprKind::Handle { entries, body, .. } => {
            for entry in entries {
                scan_non_tail_exprs(&entry.context_args, function, facts);
            }
            scan_expr_tail_recursion(body, function, tail_position, facts);
        }
        IrExprKind::ResultOk(value)
        | IrExprKind::ResultErr(value)
        | IrExprKind::OptionSome(value)
        | IrExprKind::FieldAccess { base: value, .. }
        | IrExprKind::Try(value)
        | IrExprKind::Prefix { expr: value, .. } => {
            scan_expr_tail_recursion(value, function, false, facts);
        }
        IrExprKind::ListCons { head, tail } => {
            scan_expr_tail_recursion(head, function, false, facts);
            scan_expr_tail_recursion(tail, function, false, facts);
        }
        IrExprKind::AdtVariant { payloads, .. } | IrExprKind::List(payloads) => {
            scan_non_tail_exprs(payloads, function, facts);
        }
        IrExprKind::Record(fields) => {
            for field in fields {
                scan_record_field_tail_recursion(field, function, facts);
            }
        }
        IrExprKind::Dict(entries) => {
            for entry in entries {
                scan_expr_tail_recursion(&entry.key, function, false, facts);
                scan_expr_tail_recursion(&entry.value, function, false, facts);
            }
        }
        IrExprKind::Binary { left, right, .. } => {
            scan_expr_tail_recursion(left, function, false, facts);
            scan_expr_tail_recursion(right, function, false, facts);
        }
        IrExprKind::CleanupRegion { region } => {
            scan_cleanup_region_tail_recursion(region, function, tail_position, facts);
        }
        IrExprKind::Local(_)
        | IrExprKind::ModuleValue(_)
        | IrExprKind::BoolLiteral(_)
        | IrExprKind::StringLiteral(_)
        | IrExprKind::IntLiteral(_)
        | IrExprKind::IntConstant(_)
        | IrExprKind::FloatLiteral(_)
        | IrExprKind::Unit
        | IrExprKind::FunctionValue { .. }
        | IrExprKind::OptionNone
        | IrExprKind::ListNil => {}
    }
}

fn scan_call_tail_recursion(
    target: &IrCallTarget,
    args: &[IrExpr],
    function: &str,
    tail_position: bool,
    facts: &mut TailRecursionFacts,
) {
    scan_call_target_tail_recursion(target, function, tail_position, facts);
    scan_non_tail_exprs(args, function, facts);
}

fn scan_call_target_tail_recursion(
    target: &IrCallTarget,
    function: &str,
    tail_position: bool,
    facts: &mut TailRecursionFacts,
) {
    match target {
        IrCallTarget::Function(name) if name == function && tail_position => {
            facts.has_tail_self_call = true;
        }
        IrCallTarget::Function(name) if name == function => {
            facts.has_non_tail_self_call = true;
        }
        IrCallTarget::CallsiteValue { callsite, .. } => {
            facts.has_indirect_value_call = true;
            scan_expr_tail_recursion(callsite, function, false, facts);
        }
        IrCallTarget::CallbackBoundary {
            target: IrCallbackTarget::Function(name),
            callsite,
        } if name == function && tail_position => {
            facts.has_tail_self_call = true;
            scan_expr_tail_recursion(callsite, function, false, facts);
        }
        IrCallTarget::CallbackBoundary {
            target: IrCallbackTarget::Function(name),
            callsite,
        } if name == function => {
            facts.has_non_tail_self_call = true;
            scan_expr_tail_recursion(callsite, function, false, facts);
        }
        IrCallTarget::CallbackBoundary { callsite, .. } => {
            scan_expr_tail_recursion(callsite, function, false, facts);
        }
        _ => {}
    }
}

fn scan_non_tail_exprs(exprs: &[IrExpr], function: &str, facts: &mut TailRecursionFacts) {
    for expr in exprs {
        scan_expr_tail_recursion(expr, function, false, facts);
    }
}

fn scan_cleanup_region_tail_recursion(
    region: &[IrStmt],
    function: &str,
    tail_position: bool,
    facts: &mut TailRecursionFacts,
) {
    let has_cleanup = region
        .iter()
        .any(|stmt| matches!(stmt.kind, IrStmtKind::Defer(_)));
    for stmt in region {
        match &stmt.kind {
            IrStmtKind::Let { value, .. } | IrStmtKind::Expr { value } => {
                scan_expr_tail_recursion(value, function, false, facts);
            }
            IrStmtKind::Return { value } => {
                scan_expr_tail_recursion(value, function, tail_position && !has_cleanup, facts);
            }
            IrStmtKind::Defer(block) => {
                for stmt in &block.body {
                    scan_stmt_tail_recursion(stmt, function, facts);
                }
            }
        }
    }
}

fn scan_record_field_tail_recursion(
    field: &IrRecordField,
    function: &str,
    facts: &mut TailRecursionFacts,
) {
    scan_expr_tail_recursion(&field.value, function, false, facts);
}

#[derive(Clone)]
pub(super) enum ValueRef {
    Local(u16),
    RecordField {
        base: Box<ValueRef>,
        field: String,
        runtime: String,
    },
    RuntimeUnary {
        base: Box<ValueRef>,
        method: String,
        runtime: String,
    },
    AdtPayload {
        base: Box<ValueRef>,
        index: usize,
        runtime: String,
    },
}

impl ValueRef {
    pub(super) fn emit_load(&self, code: &mut MethodCode) {
        match self {
            Self::Local(slot) => code.aload(*slot),
            Self::RecordField {
                base,
                field,
                runtime,
            } => {
                base.emit_load(code);
                code.ldc_string(field);
                code.invokestatic(
                    runtime,
                    "recordField",
                    "(Ljava/lang/Object;Ljava/lang/String;)Ljava/lang/Object;",
                );
            }
            Self::RuntimeUnary {
                base,
                method,
                runtime,
            } => {
                base.emit_load(code);
                code.invokestatic(runtime, method, "(Ljava/lang/Object;)Ljava/lang/Object;");
            }
            Self::AdtPayload {
                base,
                index,
                runtime,
            } => {
                base.emit_load(code);
                code.push_i32(*index as i32);
                code.invokestatic(
                    runtime,
                    "adtPayload",
                    "(Ljava/lang/Object;I)Ljava/lang/Object;",
                );
            }
        }
    }
}

pub(super) fn object_method_descriptor(arg_count: usize) -> String {
    let mut descriptor = "(".to_string();
    for _ in 0..arg_count {
        descriptor.push_str("Ljava/lang/Object;");
    }
    descriptor.push_str(")Ljava/lang/Object;");
    descriptor
}

include!(concat!(env!("OUT_DIR"), "/runtime_classes.rs"));

pub(super) fn runtime_classes() -> Vec<JvmClassFile> {
    RUNTIME_CLASSES
        .iter()
        .map(|(path, contents)| JvmClassFile {
            path: (*path).to_string(),
            contents: contents.to_vec(),
        })
        .collect()
}
