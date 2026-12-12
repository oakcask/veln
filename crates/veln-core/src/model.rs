use veln_ast::{BinaryOp, ContractKind, NodeId, PredicateRemainder, PrefixOp, Visibility};
use veln_source::SourceSpan;

use crate::{CoreReadiness, CoreType};

/// An immutable checked-core snapshot. Builders remain separate from the
/// completed program witness; rebuilding always requires completion validation.
///
/// ```compile_fail
/// use veln_core::CheckedProgram;
/// fn edit(program: &mut CheckedProgram) { program.functions.clear(); }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct CheckedProgram {
    pub(crate) parts: CheckedProgramParts,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CheckedProgramParts {
    pub functions: Vec<CoreFunction>,
    pub effects: Vec<CoreEffectDecl>,
    pub module_values: Vec<CoreModuleValueDecl>,
    pub schema_refinement_validators: Vec<CoreSchemaRefinementValidationSpec>,
    pub readiness: CoreReadiness,
}

impl CheckedProgram {
    pub fn new(parts: CheckedProgramParts) -> Self {
        Self { parts }
    }
    pub fn into_parts(self) -> CheckedProgramParts {
        self.parts
    }
}

impl std::ops::Deref for CheckedProgram {
    type Target = CheckedProgramParts;
    fn deref(&self) -> &Self::Target {
        &self.parts
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSchemaRefinementValidationSpec {
    pub schema_name: String,
    pub declaration_name: String,
    pub plan: CoreSchemaRefinementPlan,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSchemaRefinementPlan {
    pub root: usize,
    pub nodes: Vec<CoreSchemaRefinementPlanNode>,
}

impl CoreSchemaRefinementPlan {
    pub fn node(&self, index: usize) -> &CoreSchemaRefinementPlanNode {
        &self.nodes[index]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreSchemaRefinementPlanNode {
    Variant(Vec<String>),
    Adt {
        expected_variants: Vec<String>,
        variants: Vec<CoreSchemaRefinementVariant>,
    },
    Record(Vec<CoreSchemaRefinementField>),
    Option(usize),
    Result {
        ok: Option<usize>,
        err: Option<usize>,
    },
    List(usize),
    Vec(usize),
    Dict(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSchemaRefinementVariant {
    pub name: String,
    pub payloads: Vec<CoreSchemaRefinementPayload>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSchemaRefinementPayload {
    pub index: usize,
    pub path_segment: String,
    pub plan: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSchemaRefinementField {
    pub name: String,
    pub plan: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CoreModuleValueIdentity {
    pub package: Option<String>,
    pub module: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreModuleValueDecl {
    pub node_id: NodeId,
    pub identity: CoreModuleValueIdentity,
    pub annotation: String,
    pub ty: CoreType,
    pub visibility: Visibility,
    pub initializer: CoreExpr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreEffectDecl {
    pub node_id: NodeId,
    pub name: String,
    pub visibility: Visibility,
    pub operations: Vec<CoreEffectOperationDecl>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreEffectOperationDecl {
    pub node_id: NodeId,
    pub name: String,
    pub params: Vec<CoreType>,
    pub return_type: CoreType,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreFunction {
    pub node_id: NodeId,
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<CoreParam>,
    pub return_binding: Option<String>,
    pub return_type: CoreType,
    pub effects: Vec<String>,
    pub callsite: bool,
    pub contracts: Vec<CoreContract>,
    pub body: CoreCleanupRegion,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreCleanupRegion {
    pub statements: Vec<CoreStmt>,
}

impl CoreCleanupRegion {
    pub fn new(statements: Vec<CoreStmt>) -> Self {
        Self { statements }
    }
}

impl std::ops::Deref for CoreCleanupRegion {
    type Target = [CoreStmt];

    fn deref(&self) -> &Self::Target {
        &self.statements
    }
}

impl<'a> IntoIterator for &'a CoreCleanupRegion {
    type Item = &'a CoreStmt;
    type IntoIter = std::slice::Iter<'a, CoreStmt>;

    fn into_iter(self) -> Self::IntoIter {
        self.statements.iter()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreParam {
    pub node_id: NodeId,
    pub name: String,
    pub ty: CoreType,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreContract {
    pub node_id: NodeId,
    pub kind: ContractKind,
    pub predicate: String,
    pub float_literals: Vec<CoreFloatLiteral>,
    pub remainder_spans: Vec<PredicateRemainder>,
    pub callsite_calls: Vec<CoreContractCall>,
    pub obligation_status: ContractObligationStatus,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreFloatLiteral {
    pub spelling: String,
    pub bits: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreContractCall {
    pub callee: String,
    pub target: String,
    pub fixed_arg_count: usize,
    pub variadic: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractObligationStatus {
    RuntimeRequired,
    StaticallyProven,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreStmt {
    pub node_id: NodeId,
    pub kind: CoreStmtKind,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CoreStmtKind {
    Let {
        name: String,
        ty: CoreType,
        expr: CoreExpr,
    },
    Expr {
        expr: CoreExpr,
    },
    Return {
        expr: CoreExpr,
    },
    Defer(CoreDeferredBlock),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreDeferredBlock {
    pub captures: Vec<CoreDeferredCapture>,
    pub body: Vec<CoreStmt>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreDeferredCapture {
    pub name: String,
    pub ty: CoreType,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreExpr {
    pub node_id: NodeId,
    pub ty: CoreType,
    pub kind: CoreExprKind,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CoreExprKind {
    Missing,
    Hole {
        label: Option<String>,
    },
    Local(String),
    ModuleValue(CoreModuleValueIdentity),
    BoolLiteral(bool),
    StringLiteral(String),
    IntLiteral(String),
    /// A trusted scalar value that is not constrained by source literal syntax.
    IntConstant(i64),
    FloatLiteral(f64),
    Unit,
    FunctionValue {
        name: String,
        callsite: bool,
    },
    ResultOk(Box<CoreExpr>),
    ResultErr(Box<CoreExpr>),
    OptionSome(Box<CoreExpr>),
    OptionNone,
    ListNil,
    ListCons {
        head: Box<CoreExpr>,
        tail: Box<CoreExpr>,
    },
    AdtVariant {
        name: Vec<String>,
        payloads: Vec<CoreExpr>,
    },
    Call {
        target: CoreCallTarget,
        args: Vec<CoreExpr>,
    },
    Perform {
        effect: String,
        operation: String,
        args: Vec<CoreExpr>,
    },
    Handle {
        entries: Vec<CoreHandlerApplication>,
        body: Box<CoreExpr>,
    },
    FieldAccess {
        base: Box<CoreExpr>,
        field: String,
    },
    Try(Box<CoreExpr>),
    Record(Vec<CoreRecordField>),
    Dict(Vec<CoreDictEntry>),
    List(Vec<CoreExpr>),
    Match {
        scrutinee: Box<CoreExpr>,
        arms: Vec<CoreMatchArm>,
    },
    CleanupRegion {
        region: CoreCleanupRegion,
    },
    Prefix {
        op: PrefixOp,
        expr: Box<CoreExpr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<CoreExpr>,
        right: Box<CoreExpr>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreHandlerProvider {
    pub operation: String,
    pub function: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreHandlerApplication {
    pub effect: String,
    pub providers: Vec<CoreHandlerProvider>,
    pub context_args: Vec<CoreExpr>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CoreCallTarget {
    Function(String),
    SchemaDecode(String),
    SchemaDecodeStep(String),
    SchemaNeutralDecode(String),
    SchemaNeutralEncode(String),
    SchemaEncode(String),
    SchemaEncodeStep(String),
    SchemaValidate(String),
    SchemaRefinementValidate(String),
    StdioBuiltin(String),
    ConcurrencyBuiltin(String),
    StandardLibraryBuiltin(String),
    PreludeBuiltin(String),
    CallbackBoundary {
        target: CoreCallbackTarget,
        callsite: Box<CoreExpr>,
    },
    Value(String),
    CallsiteValue {
        name: String,
        callsite: Box<CoreExpr>,
    },
    Unresolved(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreCallbackTarget {
    Function(String),
    ConcurrencyBuiltin(String),
    StandardLibraryBuiltin(String),
    PreludeBuiltin(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreRecordField {
    pub node_id: NodeId,
    pub name: String,
    pub expr: CoreExpr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreDictEntry {
    pub node_id: NodeId,
    pub key: CoreExpr,
    pub value: CoreExpr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreMatchArm {
    pub node_id: NodeId,
    pub pattern: CorePattern,
    pub expr: CoreExpr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CorePattern {
    pub node_id: NodeId,
    pub kind: CorePatternKind,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CorePatternKind {
    Wildcard,
    Binding(String),
    StringLiteral(String),
    IntLiteral(String),
    FloatLiteral(f64),
    BoolLiteral(bool),
    Unit,
    Record(Vec<CorePatternField>),
    Constructor {
        name: Vec<String>,
        args: Vec<CorePattern>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CorePatternField {
    pub node_id: NodeId,
    pub name: String,
    pub pattern: CorePattern,
    pub span: SourceSpan,
}
