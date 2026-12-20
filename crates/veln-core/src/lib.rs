//! Source-linked checked core representation.

mod complete;
pub use complete::{CompleteProgram, CoreCompletionError};

pub mod integer;
pub mod model;
pub mod readiness;
pub mod types;

pub use model::{
    CheckedProgram, CheckedProgramParts, ContractObligationStatus, CoreCallTarget,
    CoreCallbackTarget, CoreCleanupRegion, CoreContract, CoreContractCall, CoreDeferredBlock,
    CoreDeferredCapture, CoreDictEntry, CoreEffectDecl, CoreEffectOperationDecl, CoreExpr,
    CoreExprKind, CoreFloatLiteral, CoreFunction, CoreHandlerApplication, CoreHandlerProvider,
    CoreMatchArm, CoreModuleValueDecl, CoreModuleValueIdentity, CoreParam, CorePattern,
    CorePatternField, CorePatternKind, CoreRecordField, CoreSchemaRefinementField,
    CoreSchemaRefinementPayload, CoreSchemaRefinementPlan, CoreSchemaRefinementPlanNode,
    CoreSchemaRefinementValidationSpec, CoreSchemaRefinementVariant, CoreStmt, CoreStmtKind,
};
pub use readiness::{CoreBlocker, CoreReadiness};
pub use types::CoreType;
