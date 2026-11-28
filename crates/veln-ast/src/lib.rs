//! Arena-backed surface AST and node handles.

mod lower;
mod model;
mod satisfy;
mod traversal;
mod wire;

pub use lower::{
    lower_surface_ast, lower_surface_ast_with_module_identity,
    lower_surface_ast_with_package_module_identity,
};
pub use model::{
    BinaryOp, BodyLine, BodyLineKind, Contract, ContractKind, DictEntry, EffectBinder, EffectDecl,
    EffectOperationDecl, Expr, ExprKind, Function, FunctionBody, FunctionKind, HandlerApplication,
    HandlerDecl, HandlerOperationClauseDecl, IfBranch, InvalidName, MatchArm, ModuleHeader,
    ModuleValueDecl, NameClass, NameOccurrence, NodeId, Param, Pattern, PatternField, PatternKind,
    PredicateRemainder, PredicateRemainderChain, PredicateTokenSpan, PrefixOp, PublicAlias,
    PublicAliasKind, QualifiedPathSegment, QualifiedPathSegmentEvidence, RecordField,
    RecordFieldPath, ResolvedImportOwner, ResolvedImportTarget, ResultBinding, SatisfyClause,
    SchemaDecl, SchemaField, SchemaFieldWhereClause, SchemaFormatClause, SchemaValidationClause,
    SurfaceModule, TrustedStandardScalar, TypeAnnotationStructure, TypeBinder, TypeDecl,
    TypePathSegments, TypeVariantDecl, TypeVariantField, UseDecl, UseOrigin,
    VariantRefinementAlternative, VariantRefinementType, VariantRefinementTypeArgument, Visibility,
    index_predicate_remainder_chains, predicate_remainder_chain_ranges,
};
pub use wire::{decode_surface_module, encode_surface_module};

#[cfg(test)]
mod tests;
