use veln_source::SourceSpan;
pub use veln_syntax::{
    RecordFieldPath, TypePathSegments, VariantRefinementAlternative, VariantRefinementType,
    VariantRefinementTypeArgument,
};

mod function_body;
mod predicates;

pub use function_body::FunctionBody;
pub use predicates::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u32);

impl NodeId {
    pub(crate) fn new(value: u32) -> Self {
        Self(value)
    }

    pub fn as_u32(self) -> u32 {
        self.0
    }

    pub fn display(self, prefix: &str) -> String {
        format!("{prefix}-{}", self.0)
    }
}

#[derive(Clone, Debug)]
pub struct SurfaceModule {
    pub module: Option<ModuleHeader>,
    pub uses: Vec<UseDecl>,
    pub aliases: Vec<PublicAlias>,
    pub effects: Vec<EffectDecl>,
    pub handlers: Vec<HandlerDecl>,
    pub types: Vec<TypeDecl>,
    pub schemas: Vec<SchemaDecl>,
    pub module_values: Vec<ModuleValueDecl>,
    pub functions: Vec<Function>,
    pub invalid_names: Vec<InvalidName>,
}

#[derive(Clone, Debug)]
pub struct ModuleValueDecl {
    pub node_id: NodeId,
    pub module_name: Option<String>,
    pub package_name: Option<String>,
    pub visibility: Visibility,
    pub name: Option<String>,
    pub name_span: Option<SourceSpan>,
    pub annotation: String,
    pub annotation_span: SourceSpan,
    pub annotation_paths: Vec<TypePathSegments>,
    pub annotation_refinements: Vec<VariantRefinementType>,
    pub initializer: Expr,
    /// A scalar leaf inserted only while building the embedded standard package.
    /// Source lowering never sets this marker.
    pub trusted_standard_scalar: Option<TrustedStandardScalar>,
    pub span: SourceSpan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedStandardScalar {
    IntMin,
    FloatInfinity,
    FloatNegInfinity,
    FloatNan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameClass {
    Type,
    Constructor,
    Module,
    Function,
    ValueBinding,
}

impl NameClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Constructor => "constructor",
            Self::Module => "module",
            Self::Function => "function",
            Self::ValueBinding => "value_binding",
        }
    }

    pub fn required_initial(self) -> &'static str {
        match self {
            Self::Type | Self::Constructor => "ascii_uppercase",
            Self::Module | Self::Function | Self::ValueBinding => "ascii_lowercase",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameOccurrence {
    Declaration,
    Binding,
    PatternHead,
    AliasTarget,
    PathSegment,
}

impl NameOccurrence {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Declaration => "declaration",
            Self::Binding => "binding",
            Self::PatternHead => "pattern_head",
            Self::AliasTarget => "alias_target",
            Self::PathSegment => "path_segment",
        }
    }
}

#[derive(Clone, Debug)]
pub struct InvalidName {
    pub name: String,
    pub class: NameClass,
    pub occurrence: NameOccurrence,
    pub span: SourceSpan,
    pub enclosing_function_span: Option<SourceSpan>,
    pub segment_index: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QualifiedPathSegment {
    pub name: String,
    pub role: NameClass,
    pub occurrence: NameOccurrence,
    pub span: SourceSpan,
    pub segment_index: usize,
    pub evidence: QualifiedPathSegmentEvidence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QualifiedPathSegmentEvidence {
    Syntax,
    Resolved,
    UniqueRecovery,
}

#[derive(Clone, Debug)]
pub struct HandlerDecl {
    pub node_id: NodeId,
    pub module_name: Option<String>,
    pub package_name: Option<String>,
    pub visibility: Visibility,
    pub name: Option<String>,
    pub params: Vec<Param>,
    pub effect: Vec<String>,
    pub effect_span: SourceSpan,
    pub effects: Option<Vec<String>>,
    pub effect_spans: Option<Vec<SourceSpan>>,
    pub operation_clauses: Vec<HandlerOperationClauseDecl>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct HandlerOperationClauseDecl {
    pub node_id: NodeId,
    pub operation: Option<String>,
    pub operation_span: SourceSpan,
    pub params: Vec<Param>,
    pub body: Expr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct ModuleHeader {
    pub node_id: NodeId,
    pub name: String,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct UseDecl {
    pub node_id: NodeId,
    pub module_name: Option<String>,
    pub importing_package: Option<String>,
    pub name: String,
    pub written_name: String,
    pub alias: String,
    pub alias_span: Option<SourceSpan>,
    pub name_spans: Vec<SourceSpan>,
    pub package: Option<String>,
    pub package_span: Option<SourceSpan>,
    pub span: SourceSpan,
    pub recovered: bool,
    pub origin: UseOrigin,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ResolvedImportOwner {
    pub package: Option<String>,
    pub module: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ResolvedImportTarget {
    pub owner: ResolvedImportOwner,
    pub package: Option<String>,
    pub module: String,
}

impl UseDecl {
    /// Correct one uppercase source target segment while retaining any loaded package prefix.
    pub fn corrected_target_case(&self) -> Option<String> {
        let written_segments = self.written_name.split("::");
        let mut invalid_indices =
            written_segments
                .clone()
                .enumerate()
                .filter_map(|(index, segment)| {
                    segment
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_uppercase)
                        .then_some(index)
                });
        let invalid_index = invalid_indices.next()?;
        if invalid_indices.next().is_some() {
            return None;
        }
        let internal_segments = self.name.split("::").collect::<Vec<_>>();
        let prefix_count = internal_segments
            .len()
            .checked_sub(written_segments.count())?;
        let internal_index = prefix_count + invalid_index;
        let first = internal_segments
            .get(internal_index)?
            .as_bytes()
            .first()
            .copied()?;
        if !first.is_ascii_uppercase() {
            return None;
        }
        let byte_offset = internal_segments[..internal_index]
            .iter()
            .map(|segment| segment.len() + 2)
            .sum::<usize>();
        let mut corrected = self.name.clone();
        corrected.replace_range(
            byte_offset..byte_offset + 1,
            &(first as char).to_ascii_lowercase().to_string(),
        );
        Some(corrected)
    }

    pub fn has_explicit_alias(&self) -> bool {
        self.alias_span.is_some()
    }

    pub fn is_standard_package_import(&self) -> bool {
        self.package
            .as_deref()
            .or(self.importing_package.as_deref())
            == Some("std")
    }

    pub fn exact_paths(&self) -> Vec<String> {
        let mut paths = self
            .exact_path_candidates()
            .into_iter()
            .flatten()
            .map(str::to_string)
            .collect::<Vec<_>>();
        paths.sort();
        paths.dedup();
        paths
    }

    pub fn matches_exact_path(&self, path: &str) -> bool {
        self.exact_path_candidates().contains(&Some(path))
    }

    fn exact_path_candidates(&self) -> [Option<&str>; 4] {
        if self.is_standard_package_import() {
            [
                Some(self.written_name.as_str()),
                Some(self.name.as_str()),
                self.written_name.strip_prefix("std::"),
                self.name.strip_prefix("std::"),
            ]
        } else {
            [Some(self.written_name.as_str()), None, None, None]
        }
    }

    pub fn resolved_target(&self) -> ResolvedImportTarget {
        ResolvedImportTarget {
            owner: self.resolved_owner(),
            package: self
                .package
                .clone()
                .or_else(|| self.importing_package.clone()),
            module: self.name.clone(),
        }
    }

    pub fn resolved_owner(&self) -> ResolvedImportOwner {
        ResolvedImportOwner {
            package: self.importing_package.clone(),
            module: self.module_name.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseOrigin {
    Source,
    ImplicitStandardPrelude,
}

impl UseDecl {
    pub fn implicit_standard_prelude(module_name: String, span: SourceSpan) -> Self {
        Self {
            node_id: NodeId::new(u32::MAX),
            module_name: Some(module_name),
            importing_package: None,
            name: "std::prelude".to_string(),
            written_name: "std::prelude".to_string(),
            alias: "prelude".to_string(),
            alias_span: None,
            name_spans: Vec::new(),
            package: Some("std".to_string()),
            package_span: None,
            span,
            recovered: false,
            origin: UseOrigin::ImplicitStandardPrelude,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PublicAlias {
    pub node_id: NodeId,
    pub module_name: Option<String>,
    pub package_name: Option<String>,
    pub kind: PublicAliasKind,
    pub name: Option<String>,
    pub target: Vec<String>,
    pub target_spans: Vec<SourceSpan>,
    pub span: SourceSpan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublicAliasKind {
    Function,
    Type,
    Schema,
}

#[derive(Clone, Debug)]
pub struct EffectDecl {
    pub node_id: NodeId,
    pub module_name: Option<String>,
    pub package_name: Option<String>,
    pub visibility: Visibility,
    pub name: Option<String>,
    pub operations: Vec<EffectOperationDecl>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct EffectOperationDecl {
    pub node_id: NodeId,
    pub name: Option<String>,
    pub name_span: SourceSpan,
    pub params: Vec<Param>,
    pub return_type: Option<String>,
    pub return_type_paths: Vec<TypePathSegments>,
    pub return_type_refinements: Vec<VariantRefinementType>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct TypeDecl {
    pub node_id: NodeId,
    pub module_name: Option<String>,
    pub package_name: Option<String>,
    pub visibility: Visibility,
    pub name: Option<String>,
    pub params: Vec<String>,
    pub variants: Vec<TypeVariantDecl>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct TypeVariantDecl {
    pub node_id: NodeId,
    pub visibility: Visibility,
    pub name: Option<String>,
    pub fields: Vec<TypeVariantField>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct TypeVariantField {
    pub node_id: NodeId,
    pub positional: bool,
    pub name: String,
    pub ty: String,
    pub ty_span: SourceSpan,
    pub ty_paths: Vec<TypePathSegments>,
    pub ty_refinements: Vec<VariantRefinementType>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct SchemaDecl {
    pub node_id: NodeId,
    pub module_name: Option<String>,
    pub package_name: Option<String>,
    pub visibility: Visibility,
    pub name: Option<String>,
    pub format: Option<SchemaFormatClause>,
    pub fields: Vec<SchemaField>,
    pub validations: Vec<SchemaValidationClause>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct SchemaFormatClause {
    pub node_id: NodeId,
    pub name: String,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct SchemaField {
    pub node_id: NodeId,
    pub name: String,
    pub ty: String,
    pub ty_paths: Vec<TypePathSegments>,
    pub ty_refinements: Vec<VariantRefinementType>,
    pub where_clause: Option<SchemaFieldWhereClause>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct SchemaFieldWhereClause {
    pub node_id: NodeId,
    pub predicate: String,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct SchemaValidationClause {
    pub node_id: NodeId,
    pub predicate: String,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct Function {
    pub node_id: NodeId,
    pub module_name: Option<String>,
    pub package_name: Option<String>,
    pub kind: FunctionKind,
    pub visibility: Visibility,
    pub name: Option<String>,
    pub type_binders: Vec<TypeBinder>,
    pub effect_binder: Option<EffectBinder>,
    pub params: Vec<Param>,
    pub return_binding: Option<ResultBinding>,
    pub return_type: Option<String>,
    pub return_type_span: Option<SourceSpan>,
    pub return_type_paths: Vec<TypePathSegments>,
    pub return_type_refinements: Vec<VariantRefinementType>,
    pub effects: Option<Vec<String>>,
    pub effect_spans: Option<Vec<SourceSpan>>,
    pub callsite: Option<SourceSpan>,
    pub contracts: Vec<Contract>,
    pub body: FunctionBody,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct TypeBinder {
    pub name: String,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct EffectBinder {
    pub name: String,
    pub span: SourceSpan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FunctionKind {
    Function,
    Test,
}

impl FunctionKind {
    pub fn node_prefix(self) -> &'static str {
        match self {
            Self::Function => "fn",
            Self::Test => "test",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub node_id: NodeId,
    pub name: String,
    pub name_span: SourceSpan,
    pub ty: Option<String>,
    pub ty_span: Option<SourceSpan>,
    pub ty_paths: Vec<TypePathSegments>,
    pub ty_refinements: Vec<VariantRefinementType>,
    pub is_variadic: bool,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeAnnotationStructure {
    pub paths: Vec<TypePathSegments>,
    pub variant_refinements: Vec<VariantRefinementType>,
}

#[derive(Clone, Debug)]
pub struct ResultBinding {
    pub node_id: NodeId,
    pub name: String,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct BodyLine {
    pub node_id: NodeId,
    pub kind: BodyLineKind,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub enum BodyLineKind {
    Let {
        pattern: Pattern,
        annotation: Option<String>,
        annotation_structure: Box<TypeAnnotationStructure>,
        expr: Expr,
    },
    Expr {
        expr: Expr,
    },
    Defer {
        body: Vec<BodyLine>,
        keyword_span: SourceSpan,
        block_span: SourceSpan,
    },
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub node_id: NodeId,
    pub kind: ExprKind,
    pub span: SourceSpan,
}

impl Expr {
    pub fn callee_name_path(&self) -> Option<&[String]> {
        match &self.kind {
            ExprKind::NamePath { segments, .. } => Some(segments),
            ExprKind::TypeApply { callee, .. } => callee.callee_name_path(),
            _ => None,
        }
    }

    pub fn callee_name_path_and_type_args(&self) -> Option<(&[String], Option<&[String]>)> {
        match &self.kind {
            ExprKind::NamePath { segments, .. } => Some((segments, None)),
            ExprKind::TypeApply {
                callee, type_args, ..
            } => {
                let ExprKind::NamePath { segments, .. } = &callee.kind else {
                    return None;
                };
                Some((segments, Some(type_args)))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Missing,
    Hole {
        name: Option<String>,
        satisfy: Option<SatisfyClause>,
    },
    NamePath {
        segments: Vec<String>,
        segment_spans: Vec<SourceSpan>,
    },
    StringLiteral(String),
    IntLiteral(String),
    FloatLiteral {
        spelling: String,
        bits: Result<u64, veln_literals::FloatLiteralError>,
    },
    BoolLiteral(bool),
    Unit,
    TypeApply {
        callee: Box<Expr>,
        type_args: Vec<String>,
        type_arg_paths: Vec<Vec<TypePathSegments>>,
        type_arg_refinements: Vec<Vec<VariantRefinementType>>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    Perform {
        effect: Vec<String>,
        effect_span: SourceSpan,
        operation: String,
        operation_span: SourceSpan,
        args: Vec<Expr>,
    },
    Handle {
        body: Box<Expr>,
        entries: Vec<HandlerApplication>,
    },
    SchemaDecode {
        schema: Vec<String>,
        input: Box<Expr>,
        base: Box<Expr>,
    },
    SchemaEncode {
        schema: Vec<String>,
        value: Box<Expr>,
    },
    SchemaValidate {
        schema: Vec<String>,
        schema_spans: Vec<SourceSpan>,
        value: Box<Expr>,
        base: Box<Expr>,
    },
    FieldAccess {
        base: Box<Expr>,
        field: String,
        field_span: SourceSpan,
    },
    Try {
        expr: Box<Expr>,
        question_span: SourceSpan,
    },
    Record(Vec<RecordField>),
    Dict(Vec<DictEntry>),
    List(Vec<Expr>),
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    If {
        condition: Box<Expr>,
        then_branch: Box<Expr>,
        else_if_branches: Vec<IfBranch>,
        else_branch: Option<Box<Expr>>,
    },
    Begin {
        body: Vec<BodyLine>,
        block_span: SourceSpan,
    },
    /// A conditional branch's implicit lexical and cleanup scope.
    BranchBody {
        body: Vec<BodyLine>,
        block_span: SourceSpan,
    },
    Prefix {
        op: PrefixOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
}

#[derive(Clone, Debug)]
pub struct HandlerApplication {
    pub handler: Vec<String>,
    pub handler_span: SourceSpan,
    pub args: Vec<Expr>,
}

#[derive(Clone, Debug)]
pub struct SatisfyClause {
    pub candidate: Option<String>,
    pub candidate_span: Option<SourceSpan>,
    pub predicate: String,
    pub predicate_tokens: Vec<PredicateTokenSpan>,
    pub remainder_spans: Vec<PredicateRemainder>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct RecordField {
    pub node_id: NodeId,
    pub name: String,
    pub expr: Expr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct DictEntry {
    pub node_id: NodeId,
    pub key: Expr,
    pub value: Expr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct MatchArm {
    pub node_id: NodeId,
    pub pattern: Pattern,
    pub expr: Expr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct IfBranch {
    pub node_id: NodeId,
    pub condition: Expr,
    pub expr: Expr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct Pattern {
    pub node_id: NodeId,
    pub kind: PatternKind,
    pub span: SourceSpan,
}

impl Pattern {
    pub fn for_each_binding(&self, visitor: &mut impl FnMut(&str)) {
        match &self.kind {
            PatternKind::Binding(name) => visitor(name),
            PatternKind::Record(fields) => {
                for field in fields {
                    field.pattern.for_each_binding(visitor);
                }
            }
            PatternKind::Constructor { args, .. } => {
                for argument in args {
                    argument.for_each_binding(visitor);
                }
            }
            PatternKind::Wildcard
            | PatternKind::StringLiteral(_)
            | PatternKind::IntLiteral(_)
            | PatternKind::FloatLiteral { .. }
            | PatternKind::BoolLiteral(_)
            | PatternKind::Unit => {}
        }
    }
}

#[derive(Clone, Debug)]
pub enum PatternKind {
    Wildcard,
    Binding(String),
    StringLiteral(String),
    IntLiteral(String),
    FloatLiteral {
        spelling: String,
        bits: Result<u64, veln_literals::FloatLiteralError>,
    },
    BoolLiteral(bool),
    Unit,
    Record(Vec<PatternField>),
    Constructor {
        name: Vec<String>,
        name_spans: Vec<SourceSpan>,
        args: Vec<Pattern>,
    },
}

#[derive(Clone, Debug)]
pub struct PatternField {
    pub node_id: NodeId,
    pub name: String,
    pub pattern: Pattern,
    pub span: SourceSpan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixOp {
    Not,
    Negate,
    BitwiseNot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    PipeGreater,
    Or,
    And,
    BitwiseOr,
    BitwiseXor,
    BitwiseAnd,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    ShiftLeft,
    ShiftRight,
    ShiftRightLogical,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}
