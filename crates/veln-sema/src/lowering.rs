use veln_ast::{
    BinaryOp, BodyLine, BodyLineKind, DictEntry, EffectDecl, EffectOperationDecl, Expr, ExprKind,
    Function, FunctionKind, HandlerDecl, IfBranch, MatchArm, Pattern, PatternField, PatternKind,
    RecordField, SurfaceModule, Visibility,
};
use veln_core::{
    CheckedProgram, ContractObligationStatus, CoreBlocker, CoreCallTarget, CoreCallbackTarget,
    CoreCleanupRegion, CoreContract, CoreContractCall, CoreDeferredBlock, CoreDeferredCapture,
    CoreDictEntry, CoreEffectDecl, CoreEffectOperationDecl, CoreExpr, CoreExprKind,
    CoreFloatLiteral, CoreFunction, CoreHandlerApplication, CoreHandlerProvider, CoreMatchArm,
    CoreModuleValueDecl, CoreModuleValueIdentity, CoreParam, CorePattern, CorePatternField,
    CorePatternKind, CoreReadiness, CoreRecordField, CoreStmt, CoreStmtKind, CoreType,
};
use veln_diagnostics::{Diagnostic, DiagnosticKind, JsonValue, Severity};
use veln_literals::{FloatLiteralError, parse_integer_literal};

use std::cell::RefCell;
use std::collections::HashMap;

use crate::adt::descriptors::{AdtConstructor, AdtVariantKind};
use crate::adt::registry::{ConstructorLookup, ConstructorShape};
use crate::adt::{type_operations as adt, unification};
use crate::call_resolution::CoreCallSignature;
use crate::contracts::contract_predicate_is_statically_true_with_float_literals;
use crate::effects::{core_concurrency_signature, is_concurrency_call};
use crate::prelude::{
    float_arithmetic_prelude_name, float_comparison_prelude_name, float_prefix_prelude_name,
    prelude_signature, qualified_prelude_signature,
};
use crate::semantic_model::{Binding, CheckedCallTypes, Type};
use crate::type_lowering::core_type;
use crate::type_syntax::{parse_type_annotation, parse_type_or_unknown};
use crate::types::environment::TypeEnvironment;
use crate::types::signatures::{
    FunctionLookup, HandlerPathResolution, SCHEMA_DECODE_STEP_TARGET_PREFIX,
    SCHEMA_ENCODE_TARGET_PREFIX, SCHEMA_NEUTRAL_ENCODE_TARGET_PREFIX,
    SCHEMA_REFINEMENT_VALIDATE_TARGET_PREFIX, UserEffectPathResolution,
    synthetic_handler_clause_function_name, synthetic_handler_clause_function_target_from_name,
};

mod call_lowering;
mod contract_lowering;
mod data_and_control_flow;
mod expression_lowering;
mod function_lowering;
mod module_value_lowering;
mod schema_lowering;

#[cfg(test)]
thread_local! {
    static CORE_CALL_SIGNATURE_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StateInitializerLoweringWork {
    pub(crate) fact_lookups: usize,
    pub(crate) materialized_type_nodes: usize,
    pub(crate) expected_record_index_entries: usize,
    pub(crate) expected_record_lookups: usize,
    pub(crate) retag_record_index_entries: usize,
    pub(crate) retag_record_lookups: usize,
}

#[cfg(test)]
thread_local! {
    static STATE_INITIALIZER_LOWERING_WORK: std::cell::Cell<StateInitializerLoweringWork> =
        const { std::cell::Cell::new(StateInitializerLoweringWork {
            fact_lookups: 0,
            materialized_type_nodes: 0,
            expected_record_index_entries: 0,
            expected_record_lookups: 0,
            retag_record_index_entries: 0,
            retag_record_lookups: 0,
        }) };
}

#[cfg(test)]
pub(crate) fn reset_state_initializer_lowering_work() {
    STATE_INITIALIZER_LOWERING_WORK.set(StateInitializerLoweringWork::default());
}

#[cfg(test)]
pub(crate) fn take_state_initializer_lowering_work() -> StateInitializerLoweringWork {
    STATE_INITIALIZER_LOWERING_WORK.replace(StateInitializerLoweringWork::default())
}

#[cfg(test)]
fn record_state_initializer_lowering_work(update: impl FnOnce(&mut StateInitializerLoweringWork)) {
    STATE_INITIALIZER_LOWERING_WORK.set({
        let mut work = STATE_INITIALIZER_LOWERING_WORK.get();
        update(&mut work);
        work
    });
}

#[cfg(test)]
fn core_type_node_count(ty: &CoreType) -> usize {
    match ty {
        CoreType::Unknown | CoreType::Erased => 1,
        CoreType::Named { args, .. } => 1 + args.iter().map(core_type_node_count).sum::<usize>(),
        CoreType::Record(fields) => {
            1 + fields
                .iter()
                .map(|(_, field)| core_type_node_count(field))
                .sum::<usize>()
        }
        CoreType::Function {
            params,
            variadic,
            return_type,
            ..
        } => {
            1 + params.iter().map(core_type_node_count).sum::<usize>()
                + variadic.as_deref().map_or(0, core_type_node_count)
                + core_type_node_count(return_type)
        }
    }
}

#[cfg(test)]
fn record_core_call_signature_work() {
    CORE_CALL_SIGNATURE_WORK.with(|work| work.set(work.get() + 1));
}

#[cfg(not(test))]
fn record_core_call_signature_work() {}

#[cfg(test)]
pub(crate) fn reset_core_call_signature_work() {
    CORE_CALL_SIGNATURE_WORK.with(|work| work.set(0));
}

#[cfg(test)]
pub(crate) fn take_core_call_signature_work() -> usize {
    CORE_CALL_SIGNATURE_WORK.with(|work| work.replace(0))
}

#[cfg(test)]
pub(crate) use module_value_lowering::{
    ModuleValueImportPreparationWork, reset_module_value_import_preparation_work,
    take_module_value_import_preparation_work,
};

#[derive(Clone)]
struct CoreBinding {
    name: String,
    ty: CoreType,
}

struct IfLoweringTarget<'a> {
    node_id: veln_ast::NodeId,
    span: &'a veln_source::SourceSpan,
}

struct CoreLowerer<'a> {
    function: &'a Function,
    environment: &'a TypeEnvironment,
    checked_call_types: &'a crate::semantic_model::FunctionCallTypes,
    block_unsupported_callsite_runtime: bool,
    bindings: Vec<CoreBinding>,
    blockers: Vec<CoreBlocker>,
    diagnostics: Vec<Diagnostic>,
    generated_local_count: usize,
    defer_capture_boundaries: Vec<usize>,
    defer_captures: Vec<Vec<CoreDeferredCapture>>,
    shallow_type_cache: RefCell<HashMap<veln_ast::NodeId, Option<CoreType>>>,
}

impl CoreLowerer<'_> {
    fn invalid_float_literal(&mut self, error: FloatLiteralError, span: &veln_source::SourceSpan) {
        let message = match error {
            FloatLiteralError::Overflow => {
                "Float literal is too large to round to a finite Float value"
            }
            FloatLiteralError::Underflow => {
                "nonzero Float literal is too small to round to a nonzero Float value"
            }
            FloatLiteralError::InvalidSyntax => "Float literal has invalid syntax",
        };
        self.diagnostics.push(Diagnostic::new(
            "core.invalid_float_literal",
            Severity::Error,
            DiagnosticKind::Type,
            message,
            Some(span.clone()),
            JsonValue::object([("phase", JsonValue::string("core_lowering"))]),
        ));
    }

    fn core_type_annotation(&self, annotation: &str) -> CoreType {
        let ty = parse_type_or_unknown(Some(annotation));
        let ty = self.environment.canonicalize_type_annotation_in_owner(
            ty,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        );
        core_type(&ty)
    }

    fn parsed_core_type(&self, ty: Type) -> CoreType {
        let ty = self.environment.canonicalize_type_annotation_in_owner(
            ty,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        );
        core_type(&ty)
    }
}

pub(crate) struct CoreLoweringOutput {
    pub(crate) program: CheckedProgram,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

#[derive(Default)]
struct LoweredFunctions {
    functions: Vec<CoreFunction>,
    blockers: Vec<CoreBlocker>,
    diagnostics: Vec<Diagnostic>,
}

impl LoweredFunctions {
    fn push(
        &mut self,
        function: &Function,
        environment: &TypeEnvironment,
        checked_call_types: &CheckedCallTypes,
        block_unsupported_callsite_runtime: bool,
    ) {
        let function_key = (
            function.package_name.clone(),
            function.module_name.clone(),
            function.name.clone().unwrap_or_default(),
        );
        let empty = crate::semantic_model::FunctionCallTypes::default();
        let mut lowerer = CoreLowerer::new(
            function,
            environment,
            checked_call_types.get(&function_key).unwrap_or(&empty),
            block_unsupported_callsite_runtime,
        );
        self.functions.push(lowerer.lower_function());
        self.blockers.extend(lowerer.blockers);
        self.diagnostics.extend(lowerer.diagnostics);
    }
}

pub(crate) fn lower_surface_module_to_core(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    checked_call_types: &CheckedCallTypes,
) -> CoreLoweringOutput {
    lower_surface_module_to_core_if(module, environment, checked_call_types, false, |_| true)
}

pub(crate) fn lower_executable_surface_module_to_core(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    checked_call_types: &CheckedCallTypes,
) -> CoreLoweringOutput {
    lower_surface_module_to_core_if(module, environment, checked_call_types, true, |_| true)
}

pub(crate) fn lower_project_surface_module_to_core(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    checked_call_types: &CheckedCallTypes,
) -> CoreLoweringOutput {
    let has_application_functions = module
        .functions
        .iter()
        .any(|function| function.package_name.as_deref() != Some(veln_stdlib::PACKAGE_NAME));
    lower_surface_module_to_core_if(module, environment, checked_call_types, false, |function| {
        !has_application_functions
            || function.package_name.as_deref() != Some(veln_stdlib::PACKAGE_NAME)
    })
}

fn lower_surface_module_to_core_if(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    checked_call_types: &CheckedCallTypes,
    block_unsupported_callsite_runtime: bool,
    include: impl Fn(&Function) -> bool,
) -> CoreLoweringOutput {
    let LoweredFunctions {
        functions,
        blockers,
        diagnostics,
    } = lower_module_functions(
        module,
        environment,
        checked_call_types,
        block_unsupported_callsite_runtime,
        include,
    );
    let readiness = if blockers.is_empty() {
        CoreReadiness::Complete
    } else {
        CoreReadiness::Blocked(blockers)
    };
    CoreLoweringOutput {
        program: CheckedProgram::new(veln_core::CheckedProgramParts {
            functions,
            effects: module
                .effects
                .iter()
                .filter_map(|effect| lower_effect_decl(effect, environment))
                .collect(),
            module_values: module_value_lowering::lower_module_values(module, environment),
            schema_refinement_validators: crate::schema::ir::schema_refinement_validation_specs(
                module,
            ),
            readiness,
        }),
        diagnostics,
    }
}

fn lower_module_functions(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
    checked_call_types: &CheckedCallTypes,
    block_unsupported_callsite_runtime: bool,
    include: impl Fn(&Function) -> bool,
) -> LoweredFunctions {
    let mut lowered = LoweredFunctions::default();
    for function in module.functions.iter().filter(|function| include(function)) {
        lowered.push(
            function,
            environment,
            checked_call_types,
            block_unsupported_callsite_runtime,
        );
    }
    for handler in &module.handlers {
        for function in lower_handler_clause_functions(handler, environment) {
            lowered.push(
                &function,
                environment,
                checked_call_types,
                block_unsupported_callsite_runtime,
            );
        }
    }
    lowered
}

fn lower_effect_decl(effect: &EffectDecl, environment: &TypeEnvironment) -> Option<CoreEffectDecl> {
    Some(CoreEffectDecl {
        node_id: effect.node_id,
        name: effect.name.clone()?,
        visibility: effect.visibility,
        operations: effect
            .operations
            .iter()
            .filter_map(|operation| lower_effect_operation(operation, effect, environment))
            .collect(),
        span: effect.span.clone(),
    })
}

fn lower_effect_operation(
    operation: &EffectOperationDecl,
    effect: &EffectDecl,
    environment: &TypeEnvironment,
) -> Option<CoreEffectOperationDecl> {
    let lower_type = |annotation| {
        core_type(&environment.canonicalize_type_annotation_in_owner(
            parse_type_or_unknown(annotation),
            effect.module_name.as_deref(),
            effect.package_name.as_deref(),
        ))
    };
    Some(CoreEffectOperationDecl {
        node_id: operation.node_id,
        name: operation.name.clone()?,
        params: operation
            .params
            .iter()
            .map(|param| lower_type(param.ty.as_deref()))
            .collect(),
        return_type: lower_type(operation.return_type.as_deref()),
        span: operation.span.clone(),
    })
}

fn lower_handler_clause_functions(
    handler: &HandlerDecl,
    environment: &TypeEnvironment,
) -> Vec<Function> {
    let effect = match environment.resolve_user_effect_path_in_owner(
        &handler.effect,
        handler.module_name.as_deref(),
        handler.package_name.as_deref(),
    ) {
        UserEffectPathResolution::Found(effect) => effect,
        UserEffectPathResolution::PrivateCompanionTargetMismatch { .. }
        | UserEffectPathResolution::QuarantinedImportTarget
        | UserEffectPathResolution::Missing => return Vec::new(),
    };
    handler
        .operation_clauses
        .iter()
        .filter_map(|clause| {
            let operation_name = clause.operation.as_deref()?;
            let operation = effect
                .operations
                .iter()
                .find(|operation| operation.name == operation_name)?;
            Some(lower_handler_clause_function(handler, clause, operation))
        })
        .collect()
}

pub(crate) fn lower_handler_clause_function(
    handler: &HandlerDecl,
    clause: &veln_ast::HandlerOperationClauseDecl,
    operation: &crate::types::signatures::EffectOperationSignature,
) -> Function {
    Function {
        node_id: clause.node_id,
        module_name: handler.module_name.clone(),
        package_name: handler.package_name.clone(),
        kind: FunctionKind::Function,
        visibility: Visibility::Private,
        name: Some(synthetic_handler_clause_function_name(
            handler.name.as_deref().unwrap_or("missing"),
            &operation.name,
        )),
        type_binders: Vec::new(),
        effect_binder: None,
        params: lower_handler_clause_params(handler, clause, operation),
        return_binding: None,
        return_type: Some(operation.return_type.render()),
        return_type_span: Some(operation.name_span.clone()),
        return_type_paths: Vec::new(),
        return_type_refinements: Vec::new(),
        effects: None,
        effect_spans: None,
        callsite: None,
        contracts: Vec::new(),
        body: vec![BodyLine {
            node_id: clause.body.node_id,
            kind: BodyLineKind::Expr {
                expr: clause.body.clone(),
            },
            span: clause.body.span.clone(),
        }]
        .into(),
        span: clause.span.clone(),
    }
}

fn lower_handler_clause_params(
    handler: &HandlerDecl,
    clause: &veln_ast::HandlerOperationClauseDecl,
    operation: &crate::types::signatures::EffectOperationSignature,
) -> Vec<veln_ast::Param> {
    let mut params = handler.params.clone();
    params.extend(
        clause
            .params
            .iter()
            .enumerate()
            .map(|(index, param)| veln_ast::Param {
                node_id: param.node_id,
                name: param.name.clone(),
                name_span: param.name_span.clone(),
                ty: operation.params.get(index).map(Type::render),
                ty_span: None,
                ty_paths: Vec::new(),
                ty_refinements: Vec::new(),
                is_variadic: false,
                span: param.span.clone(),
            }),
    );
    params
}

fn callee_symbol(callee: &Expr) -> Option<String> {
    callee
        .callee_name_path()
        .map(|segments| segments.join("::"))
}

fn expected_concurrency_type_arg_count(segments: &[String]) -> Option<usize> {
    match segments {
        [module, name] if module == "task" && name == "spawn_with" => Some(2),
        [module, _] if module == "channel" || module == "task" => Some(1),
        _ => None,
    }
}

fn render_core_type(ty: &CoreType) -> String {
    match ty {
        CoreType::Unknown => "unknown".to_string(),
        CoreType::Erased => "erased".to_string(),
        CoreType::Named { name, args } if name == "Unit" && args.is_empty() => "()".to_string(),
        CoreType::Named { name, args } if args.is_empty() => name.clone(),
        CoreType::Named { name, args } => {
            let args = args
                .iter()
                .map(render_core_type)
                .collect::<Vec<_>>()
                .join(", ");
            format!("{name}<{args}>")
        }
        CoreType::Record(fields) => {
            let fields = fields
                .iter()
                .map(|(name, ty)| format!("{name}: {}", render_core_type(ty)))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{{{fields}}}")
        }
        CoreType::Function {
            params,
            variadic,
            return_type,
            effects,
        } => {
            let mut rendered_params = params.iter().map(render_core_type).collect::<Vec<_>>();
            if let Some(variadic) = variadic {
                rendered_params.push(format!("...{}", render_core_type(variadic)));
            }
            let params = rendered_params.join(", ");
            let effects = if effects.is_empty() {
                String::new()
            } else {
                format!(" effects [{}]", effects.join(", "))
            };
            format!("fn({params}) -> {}{effects}", render_core_type(return_type))
        }
    }
}

fn constructor_arity_reason(constructor: AdtConstructor) -> &'static str {
    match constructor.descriptor.type_name.as_str() {
        "Option" => "option_constructor_arity_mismatch",
        "Result" => "result_constructor_arity_mismatch",
        _ => "constructor_arity_mismatch",
    }
}

fn core_nullary_constructor_kind(constructor: AdtConstructor) -> CoreExprKind {
    match constructor.variant.kind {
        AdtVariantKind::OptionNone => CoreExprKind::OptionNone,
        AdtVariantKind::ListNil => CoreExprKind::ListNil,
        AdtVariantKind::Source => CoreExprKind::AdtVariant {
            name: vec![
                constructor.descriptor.type_name.clone(),
                constructor.variant.name.clone(),
            ],
            payloads: Vec::new(),
        },
        _ => CoreExprKind::Missing,
    }
}

fn core_payload_constructor_kind(
    constructor: AdtConstructor,
    mut payloads: Vec<CoreExpr>,
) -> CoreExprKind {
    match constructor.variant.kind {
        AdtVariantKind::OptionSome => CoreExprKind::OptionSome(Box::new(payloads.remove(0))),
        AdtVariantKind::ResultOk => CoreExprKind::ResultOk(Box::new(payloads.remove(0))),
        AdtVariantKind::ResultErr => CoreExprKind::ResultErr(Box::new(payloads.remove(0))),
        AdtVariantKind::OptionNone => CoreExprKind::OptionNone,
        AdtVariantKind::ListNil => CoreExprKind::ListNil,
        AdtVariantKind::ListCons => {
            let head = payloads.remove(0);
            let tail = payloads.remove(0);
            CoreExprKind::ListCons {
                head: Box::new(head),
                tail: Box::new(tail),
            }
        }
        AdtVariantKind::Source => CoreExprKind::AdtVariant {
            name: vec![
                constructor.descriptor.type_name.clone(),
                constructor.variant.name.clone(),
            ],
            payloads,
        },
    }
}

fn is_ordering_op(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual
    )
}

fn binary_operand_and_result(op: BinaryOp, numeric_type: CoreType) -> (CoreType, CoreType) {
    match op {
        BinaryOp::Or | BinaryOp::And => (CoreType::bool(), CoreType::bool()),
        BinaryOp::BitwiseOr
        | BinaryOp::BitwiseXor
        | BinaryOp::BitwiseAnd
        | BinaryOp::ShiftLeft
        | BinaryOp::ShiftRight
        | BinaryOp::ShiftRightLogical => (CoreType::int(), CoreType::int()),
        BinaryOp::Equal | BinaryOp::NotEqual => (CoreType::Unknown, CoreType::bool()),
        BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => {
            (numeric_type, CoreType::bool())
        }
        BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide => {
            (numeric_type.clone(), numeric_type)
        }
        BinaryOp::Remainder => (CoreType::int(), CoreType::int()),
        BinaryOp::PipeGreater => unreachable!("pipeline handled before binary lowering"),
    }
}
