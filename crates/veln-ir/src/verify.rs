//! Structural consistency at the typed-IR boundary, not a second type checker.
//!
//! Named types no longer carry nominal identity or generic substitutions here;
//! erasure, assignability, effect-row solving and builtin ABI admission belong to
//! sema. Node IDs are source-local (and may be shared by synthetic expressions).

use crate::*;
use std::collections::{HashMap, HashSet};
use veln_ast::NodeId;

/// Declarations available to a partially linked module. Populate this from a
/// declaration environment, never from the references being verified.
#[derive(Default)]
pub struct KnownSymbols {
    functions: HashMap<String, (usize, bool)>,
    module_values: HashSet<CoreModuleValueIdentity>,
}

impl KnownSymbols {
    pub fn insert_function(&mut self, name: String, arity: usize, variadic: bool) {
        self.functions.insert(name, (arity, variadic));
    }

    pub fn insert_module_value(&mut self, identity: CoreModuleValueIdentity) {
        self.module_values.insert(identity);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IrViolation {
    pub node_id: Option<NodeId>,
    pub kind: IrViolationKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IrViolationKind {
    UnknownType,
    DuplicateFunction(String),
    DuplicateModuleValue(CoreModuleValueIdentity),
    UnknownFunction(String),
    UnknownModuleValue(CoreModuleValueIdentity),
    Arity {
        target: String,
        expected: usize,
        actual: usize,
        variadic: bool,
    },
    UnboundLocal(String),
    DuplicateBinding(String),
    InvalidRefinementIndex {
        index: usize,
        nodes: usize,
    },
}

/// Verify a closed program. Violations describe compiler bugs, not source errors.
pub fn verify(program: &TypedProgram) -> Result<(), Vec<IrViolation>> {
    verify_with_symbols(program, &KnownSymbols::default())
}

/// Verify a module with an explicit declaration-backed external symbol table.
pub fn verify_with_symbols(
    program: &TypedProgram,
    external: &KnownSymbols,
) -> Result<(), Vec<IrViolation>> {
    let mut verifier = Verifier {
        functions: HashMap::new(),
        values: HashSet::new(),
        external,
        errors: vec![],
    };
    for function in &program.functions {
        if verifier
            .functions
            .insert(&function.name, function.params.len())
            .is_some()
        {
            verifier.error(
                Some(function.node_id),
                IrViolationKind::DuplicateFunction(function.name.clone()),
            );
        }
    }
    for value in &program.module_values {
        if !verifier.values.insert(&value.identity) {
            verifier.error(
                Some(value.node_id),
                IrViolationKind::DuplicateModuleValue(value.identity.clone()),
            );
        }
    }
    for function in &program.functions {
        verifier.ty(function.node_id, &function.return_type);
        let mut scope = Scope::default();
        // Generated handler functions flatten captured context and operation
        // parameters. A later operation parameter may legally shadow a capture.
        for param in &function.params {
            verifier.ty(param.node_id, &param.ty);
            scope.bind(&param.name);
        }
        verifier.walk(vec![Work::Region(&function.body.statements)], scope);
    }
    for value in &program.module_values {
        verifier.ty(value.node_id, &value.ty);
        verifier.walk(vec![Work::Expr(&value.initializer)], Scope::default());
    }
    for spec in &program.schema_refinement_validators {
        verifier.plan(&spec.plan);
    }
    let mut decoders: Vec<_> = program.schema_decoders.iter().collect();
    while let Some(spec) = decoders.pop() {
        for field in &spec.fields {
            if let Some(plan) = &field.refinement_plan {
                verifier.plan(plan);
            }
            decoders.extend(field.payload_schema.as_deref());
            if let Some(repeat) = &field.repeat {
                decoders.extend(repeat.payload_schema.as_deref());
            }
            if let Some(dispatch) = &field.dispatch {
                decoders.extend(
                    dispatch
                        .cases
                        .iter()
                        .filter_map(|case| case.payload_schema.as_deref()),
                );
            }
        }
    }
    if verifier.errors.is_empty() {
        Ok(())
    } else {
        Err(verifier.errors)
    }
}

struct Verifier<'a> {
    functions: HashMap<&'a str, usize>,
    values: HashSet<&'a CoreModuleValueIdentity>,
    external: &'a KnownSymbols,
    errors: Vec<IrViolation>,
}

// A journal avoids cloning the enclosing name set at every nested region/arm.
// The floor isolates deferred bodies from uncaptured enclosing locals.
#[derive(Default)]
struct Scope<'a> {
    names: HashMap<&'a str, Vec<usize>>,
    journal: Vec<&'a str>,
    floor: usize,
}
impl<'a> Scope<'a> {
    fn bind(&mut self, name: &'a str) {
        self.names.entry(name).or_default().push(self.journal.len());
        self.journal.push(name);
    }
    fn contains(&self, name: &str) -> bool {
        self.names
            .get(name)
            .and_then(|positions| positions.last())
            .is_some_and(|pos| *pos >= self.floor)
    }
    fn restore(&mut self, checkpoint: usize, floor: usize) {
        while self.journal.len() > checkpoint {
            let name = self.journal.pop().unwrap();
            let positions = self.names.get_mut(name).unwrap();
            positions.pop();
            if positions.is_empty() {
                self.names.remove(name);
            }
        }
        self.floor = floor;
    }
}

enum Work<'a> {
    Expr(&'a IrExpr),
    Stmt(&'a IrStmt),
    Region(&'a [IrStmt]),
    Arm(&'a IrMatchArm),
    Bind(&'a str),
    Restore(usize, usize),
}

impl<'a> Verifier<'a> {
    fn error(&mut self, node_id: Option<NodeId>, kind: IrViolationKind) {
        self.errors.push(IrViolation { node_id, kind });
    }
    fn ty(&mut self, node: NodeId, ty: &CoreType) {
        // Scalar leaves need no work-stack allocation.
        if matches!(ty, CoreType::Erased)
            || matches!(ty, CoreType::Named { args, .. } if args.is_empty())
        {
            visit();
            return;
        }
        let mut types = vec![ty];
        while let Some(ty) = types.pop() {
            visit();
            match ty {
                CoreType::Unknown => self.error(Some(node), IrViolationKind::UnknownType),
                CoreType::Erased => {}
                CoreType::Named { args, .. } => types.extend(args),
                CoreType::Record(fields) => types.extend(fields.iter().map(|(_, ty)| ty)),
                CoreType::Function {
                    params,
                    variadic,
                    return_type,
                    ..
                } => {
                    types.extend(params);
                    types.extend(variadic.as_deref());
                    types.push(return_type);
                }
            }
        }
    }
    fn function(&mut self, node: NodeId, name: &str, actual: Option<usize>) {
        let shape = self
            .functions
            .get(name)
            .map(|arity| (*arity, false))
            .or_else(|| self.external.functions.get(name).copied());
        match shape {
            None => self.error(Some(node), IrViolationKind::UnknownFunction(name.into())),
            Some((expected, variadic)) => {
                if let Some(actual) = actual.filter(|actual| {
                    if variadic {
                        *actual < expected
                    } else {
                        *actual != expected
                    }
                }) {
                    self.error(
                        Some(node),
                        IrViolationKind::Arity {
                            target: name.into(),
                            expected,
                            actual,
                            variadic,
                        },
                    );
                }
            }
        }
    }
    fn local(&mut self, node: NodeId, name: &str, scope: &Scope<'_>) {
        if !scope.contains(name) {
            self.error(Some(node), IrViolationKind::UnboundLocal(name.into()));
        }
    }
    fn plan(&mut self, plan: &IrSchemaRefinementPlan) {
        let mut check = |index| {
            if index >= plan.nodes.len() {
                self.error(
                    None,
                    IrViolationKind::InvalidRefinementIndex {
                        index,
                        nodes: plan.nodes.len(),
                    },
                );
            }
        };
        check(plan.root);
        for node in &plan.nodes {
            visit();
            match node {
                IrSchemaRefinementPlanNode::Variant(_) => {}
                IrSchemaRefinementPlanNode::Adt { variants, .. } => {
                    for variant in variants {
                        for payload in &variant.payloads {
                            check(payload.plan);
                        }
                    }
                }
                IrSchemaRefinementPlanNode::Record(fields) => {
                    for field in fields {
                        check(field.plan);
                    }
                }
                IrSchemaRefinementPlanNode::Option(index)
                | IrSchemaRefinementPlanNode::List(index)
                | IrSchemaRefinementPlanNode::Vec(index)
                | IrSchemaRefinementPlanNode::Dict(index) => check(*index),
                IrSchemaRefinementPlanNode::Result { ok, err } => {
                    for index in ok.iter().chain(err) {
                        check(*index);
                    }
                }
            }
        }
    }
    fn walk(&mut self, mut work: Vec<Work<'a>>, mut scope: Scope<'a>) {
        while let Some(item) = work.pop() {
            visit();
            match item {
                Work::Restore(checkpoint, floor) => scope.restore(checkpoint, floor),
                Work::Bind(name) => scope.bind(name),
                Work::Region(statements) => {
                    work.push(Work::Restore(scope.journal.len(), scope.floor));
                    work.extend(statements.iter().rev().map(Work::Stmt));
                }
                Work::Arm(arm) => {
                    work.push(Work::Restore(scope.journal.len(), scope.floor));
                    let mut patterns = vec![&arm.pattern];
                    let mut names = HashSet::new();
                    while let Some(pattern) = patterns.pop() {
                        visit();
                        match &pattern.kind {
                            IrPatternKind::Binding(name) => {
                                if !names.insert(name.as_str()) {
                                    self.error(
                                        Some(pattern.node_id),
                                        IrViolationKind::DuplicateBinding(name.clone()),
                                    );
                                }
                                scope.bind(name);
                            }
                            IrPatternKind::Record(fields) => {
                                patterns.extend(fields.iter().map(|field| &field.pattern))
                            }
                            IrPatternKind::Constructor { args, .. } => patterns.extend(args),
                            IrPatternKind::Wildcard
                            | IrPatternKind::StringLiteral(_)
                            | IrPatternKind::IntLiteral(_)
                            | IrPatternKind::FloatLiteral(_)
                            | IrPatternKind::BoolLiteral(_)
                            | IrPatternKind::Unit => {}
                        }
                    }
                    work.push(Work::Expr(&arm.value));
                }
                Work::Stmt(statement) => match &statement.kind {
                    IrStmtKind::Let { name, ty, value } => {
                        self.ty(statement.node_id, ty);
                        work.push(Work::Bind(name));
                        work.push(Work::Expr(value));
                    }
                    IrStmtKind::Expr { value } | IrStmtKind::Return { value } => {
                        work.push(Work::Expr(value))
                    }
                    IrStmtKind::Defer(deferred) => {
                        for capture in &deferred.captures {
                            self.ty(statement.node_id, &capture.ty);
                            self.local(statement.node_id, &capture.name, &scope);
                        }
                        work.push(Work::Restore(scope.journal.len(), scope.floor));
                        scope.floor = scope.journal.len();
                        for capture in &deferred.captures {
                            scope.bind(&capture.name);
                        }
                        work.extend(deferred.body.iter().rev().map(Work::Stmt));
                    }
                },
                Work::Expr(expr) => {
                    self.ty(expr.node_id, &expr.ty);
                    match &expr.kind {
                        IrExprKind::Local(name) => self.local(expr.node_id, name, &scope),
                        IrExprKind::ModuleValue(identity) => {
                            if !self.values.contains(identity)
                                && !self.external.module_values.contains(identity)
                            {
                                self.error(
                                    Some(expr.node_id),
                                    IrViolationKind::UnknownModuleValue(identity.clone()),
                                );
                            }
                        }
                        IrExprKind::FunctionValue { name, .. } => {
                            self.function(expr.node_id, name, None)
                        }
                        IrExprKind::ResultOk(value)
                        | IrExprKind::ResultErr(value)
                        | IrExprKind::OptionSome(value)
                        | IrExprKind::Try(value)
                        | IrExprKind::Prefix { expr: value, .. }
                        | IrExprKind::FieldAccess { base: value, .. } => {
                            work.push(Work::Expr(value))
                        }
                        IrExprKind::ListCons {
                            head: left,
                            tail: right,
                        }
                        | IrExprKind::Binary { left, right, .. } => {
                            work.push(Work::Expr(right));
                            work.push(Work::Expr(left));
                        }
                        IrExprKind::AdtVariant { payloads, .. }
                        | IrExprKind::List(payloads)
                        | IrExprKind::Perform { args: payloads, .. } => {
                            work.extend(payloads.iter().rev().map(Work::Expr))
                        }
                        IrExprKind::Record(fields) => {
                            work.extend(fields.iter().rev().map(|field| Work::Expr(&field.value)))
                        }
                        IrExprKind::Dict(entries) => {
                            for entry in entries.iter().rev() {
                                work.push(Work::Expr(&entry.value));
                                work.push(Work::Expr(&entry.key));
                            }
                        }
                        IrExprKind::CleanupRegion { region } => {
                            work.push(Work::Region(&region.statements))
                        }
                        IrExprKind::Match { scrutinee, arms } => {
                            work.extend(arms.iter().rev().map(Work::Arm));
                            work.push(Work::Expr(scrutinee));
                        }
                        IrExprKind::Handle { entries, body } => {
                            work.push(Work::Expr(body));
                            for entry in entries.iter().rev() {
                                for provider in &entry.providers {
                                    self.function(expr.node_id, &provider.function, None);
                                }
                                work.extend(entry.context_args.iter().rev().map(Work::Expr));
                            }
                        }
                        IrExprKind::Call { target, args } => {
                            match target {
                                IrCallTarget::Function(name) => {
                                    self.function(expr.node_id, name, Some(args.len()))
                                }
                                IrCallTarget::CallbackBoundary { target, callsite } => {
                                    if let IrCallbackTarget::Function(name) = target {
                                        self.function(expr.node_id, name, Some(args.len()));
                                    }
                                    work.push(Work::Expr(callsite));
                                }
                                IrCallTarget::CallsiteValue { name, callsite } => {
                                    self.local(expr.node_id, name, &scope);
                                    work.push(Work::Expr(callsite));
                                }
                                // Classified schema/host targets have separate registries/ABIs.
                                IrCallTarget::SchemaDecode(_)
                                | IrCallTarget::SchemaDecodeStep(_)
                                | IrCallTarget::SchemaNeutralDecode(_)
                                | IrCallTarget::SchemaNeutralEncode(_)
                                | IrCallTarget::SchemaEncode(_)
                                | IrCallTarget::SchemaEncodeStep(_)
                                | IrCallTarget::SchemaValidate(_)
                                | IrCallTarget::SchemaRefinementValidate(_)
                                | IrCallTarget::StdioBuiltin(_)
                                | IrCallTarget::ConcurrencyBuiltin(_)
                                | IrCallTarget::StandardLibraryBuiltin(_)
                                | IrCallTarget::PreludeBuiltin(_) => {}
                            }
                            work.extend(args.iter().rev().map(Work::Expr));
                        }
                        IrExprKind::BoolLiteral(_)
                        | IrExprKind::StringLiteral(_)
                        | IrExprKind::IntLiteral(_)
                        | IrExprKind::IntConstant(_)
                        | IrExprKind::FloatLiteral(_)
                        | IrExprKind::Unit
                        | IrExprKind::OptionNone
                        | IrExprKind::ListNil => {}
                    }
                }
            }
        }
    }
}

#[inline]
fn visit() {
    #[cfg(test)]
    VISITS.set(VISITS.get() + 1);
}
#[cfg(test)]
thread_local! { static VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
#[cfg(test)]
mod tests;
