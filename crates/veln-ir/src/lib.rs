//! Runtime-neutral typed IR.

pub mod lowering;
pub mod model;
pub mod verify;

pub use verify::{IrViolation, IrViolationKind, KnownSymbols, verify, verify_with_symbols};

pub use lowering::{IrLowerError, lower_checked_core};
pub use model::{
    IrCallTarget, IrCallbackTarget, IrCleanupRegion, IrContract, IrDeferredBlock,
    IrDeferredCapture, IrDictEntry, IrExpr, IrExprKind, IrFunction, IrHandlerApplication,
    IrHandlerProvider, IrMatchArm, IrModuleValueDecl, IrParam, IrPattern, IrPatternField,
    IrPatternKind, IrRecordField, IrSchemaDecodeDispatch, IrSchemaDecodeDispatchCase,
    IrSchemaDecodeField, IrSchemaDecodeSpec, IrSchemaRefinementField, IrSchemaRefinementPayload,
    IrSchemaRefinementPlan, IrSchemaRefinementPlanNode, IrSchemaRefinementValidationSpec,
    IrSchemaRefinementVariant, IrSchemaRepeat, IrSchemaReservedBits, IrSchemaVariantRefinement,
    IrStmt, IrStmtKind, TypedProgram,
};
pub use veln_core::{
    ContractObligationStatus, CoreContractCall, CoreModuleValueIdentity, CoreType,
};
