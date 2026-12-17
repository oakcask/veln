mod publication;
pub(in crate::types) use publication::FunctionSignatureFacts;
pub(crate) use publication::{FunctionPublication, PublishedModuleValueSignature};

use veln_ast::{ModuleValueDecl, NodeId, SchemaField, Visibility};
use veln_source::SourceSpan;

use crate::semantic_model::{GroundType, Type, TypeArgs};

#[derive(Clone)]
pub(crate) struct ModuleValueSignature {
    pub(crate) declaration: ModuleValueDecl,
    ty: Result<GroundType, Type>,
    pub(crate) available: bool,
}

pub(crate) type ModuleValueIdentity = (Option<String>, Option<String>, String);

impl ModuleValueSignature {
    pub(in crate::types) fn new(declaration: ModuleValueDecl, ty: Type) -> Self {
        Self {
            declaration,
            ty: GroundType::try_from(ty),
            available: true,
        }
    }

    pub(in crate::types) fn set_type(&mut self, ty: Type) {
        self.ty = GroundType::try_from(ty);
    }

    pub(crate) fn recovery_type(&self) -> &Type {
        match &self.ty {
            Ok(ty) => ty.as_type(),
            Err(ty) => ty,
        }
    }

    pub(in crate::types) fn ground_type(&self) -> Option<&GroundType> {
        self.ty.as_ref().ok()
    }

    pub(crate) fn identity(&self) -> ModuleValueIdentity {
        (
            self.declaration.package_name.clone(),
            self.declaration.module_name.clone(),
            self.declaration
                .name
                .clone()
                .expect("published module value name"),
        )
    }
}

pub(crate) type BareModuleValueExposureIdentity = (Option<String>, Option<String>, String);

pub(crate) enum ModuleValueDependency {
    Identity(ModuleValueIdentity),
    BareExposure(BareModuleValueExposureIdentity),
}

#[derive(Clone, Copy)]
pub(crate) enum ModuleValueIndex {
    Unique(usize),
    Collision,
}

pub(crate) enum ModuleValueLookup<'a> {
    Available(PublishedModuleValueSignature<'a>),
    Recovery(&'a ModuleValueSignature),
    Unavailable,
    Ambiguous,
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ModuleValueAmbiguityCandidateKind {
    ModuleValue,
    Function,
    ImportTarget,
}

pub(crate) struct ModuleValueAmbiguityCandidate {
    pub(crate) kind: ModuleValueAmbiguityCandidateKind,
    pub(crate) package_name: Option<String>,
    pub(crate) module_name: String,
    pub(crate) alias: String,
    pub(crate) span: SourceSpan,
}

#[derive(Clone)]
pub(crate) struct EffectSignature {
    pub(crate) name: String,
    pub(crate) qualified_name: String,
    pub(crate) module_name: Option<String>,
    pub(crate) package_name: Option<String>,
    pub(crate) visibility: Visibility,
    pub(crate) span: SourceSpan,
    pub(crate) operations: Vec<EffectOperationSignature>,
}

#[derive(Clone)]
pub(crate) struct CompanionAccessTarget {
    pub(crate) companion_path: String,
    pub(crate) target_module: String,
}

pub(crate) enum UserEffectPathResolution<'a> {
    Found(&'a EffectSignature),
    PrivateCompanionTargetMismatch {
        effect: &'a EffectSignature,
        access: &'a CompanionAccessTarget,
    },
    QuarantinedImportTarget,
    Missing,
}

impl<'a> UserEffectPathResolution<'a> {
    pub(crate) fn found(self) -> Option<&'a EffectSignature> {
        match self {
            Self::Found(effect) => Some(effect),
            Self::PrivateCompanionTargetMismatch { .. }
            | Self::QuarantinedImportTarget
            | Self::Missing => None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct EffectOperationSignature {
    #[cfg(feature = "typing-oracle")]
    pub(crate) quarantined_signature: bool,
    pub(crate) name: String,
    pub(crate) params: Vec<Type>,
    pub(crate) return_type: Type,
    pub(crate) node_id: NodeId,
    pub(crate) name_span: SourceSpan,
}

#[derive(Clone)]
pub(crate) struct HandlerSignature {
    #[cfg(feature = "typing-oracle")]
    pub(crate) quarantined_signature: bool,
    pub(crate) declaration_span: SourceSpan,
    pub(crate) name: String,
    pub(crate) qualified_name: String,
    pub(crate) module_name: Option<String>,
    pub(crate) package_name: Option<String>,
    pub(crate) visibility: Visibility,
    pub(crate) params: Vec<Type>,
    pub(crate) effect: String,
    pub(crate) effects: Vec<String>,
    pub(crate) operation_clauses: Vec<HandlerOperationClauseSignature>,
}

#[derive(Clone)]
pub(crate) struct HandlerOperationClauseSignature {
    pub(crate) operation: String,
    pub(crate) target_name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SchemaReferenceErrorKind {
    Unresolved,
    SelectedWithoutHelper,
    Private,
    WrongKind,
    Ambiguous,
}

pub(crate) struct SchemaReferenceError {
    pub(crate) kind: SchemaReferenceErrorKind,
    pub(crate) resolved_kind: Option<&'static str>,
}

pub(crate) struct UnsupportedSchemaEncodeField {
    pub(crate) schema_name: String,
    pub(crate) schema_span: SourceSpan,
    pub(crate) field: SchemaField,
}

#[derive(Clone)]
pub(crate) struct FunctionTypeParameter {
    pub(crate) name: String,
    pub(crate) identity: String,
    pub(crate) span: SourceSpan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FunctionLowering {
    Declared,
    PreludeBuiltin,
}

#[derive(Clone)]
pub(crate) struct FunctionSignature {
    pub(crate) lowering: FunctionLowering,
    // Public names own visibility and source locations; generic eligibility,
    // recursion, and declaration notes belong to the terminal declaration.
    pub(crate) alias_declaration: Option<std::sync::Arc<FunctionSignature>>,
    pub(crate) name: String,
    pub(crate) target_name: String,
    pub(crate) module_name: Option<String>,
    pub(crate) package_name: Option<String>,
    pub(crate) visibility: Visibility,
    pub(crate) type_parameters: Vec<FunctionTypeParameter>,
    pub(crate) params: TypeArgs,
    pub(crate) variadic: Option<Type>,
    pub(crate) return_type: Type,
    // The omitted result depends on a refused constant integer divisor. Its
    // diagnostic shape is not a contextual hole that a call site can solve.
    pub(crate) refused_divisor_return: bool,
    pub(crate) effects: Vec<String>,
    pub(crate) callsite: bool,
    pub(crate) node_id: NodeId,
    pub(crate) span: SourceSpan,
}

pub(crate) const SCHEMA_DECODE_TARGET_PREFIX: &str = "schema-decode:";
pub(crate) const SCHEMA_DECODE_STEP_TARGET_PREFIX: &str = "schema-decode-step:";
pub(crate) const SCHEMA_NEUTRAL_DECODE_TARGET_PREFIX: &str = "schema-neutral-decode:";
pub(crate) const SCHEMA_NEUTRAL_ENCODE_TARGET_PREFIX: &str = "schema-neutral-encode:";
pub(crate) const SCHEMA_ENCODE_TARGET_PREFIX: &str = "schema-encode:";
pub(crate) const SCHEMA_ENCODE_STEP_TARGET_PREFIX: &str = "schema-encode-step:";
pub(crate) const SCHEMA_VALIDATE_TARGET_PREFIX: &str = "schema-validate:";
pub(crate) const SCHEMA_REFINEMENT_VALIDATE_TARGET_PREFIX: &str = "schema-refinement-validate:";

pub(crate) enum FunctionLookup<'a> {
    Found(&'a FunctionSignature),
    Ambiguous,
    Missing,
}

pub(crate) enum HandlerPathResolution<'a> {
    Found(&'a HandlerSignature),
    PrivateCompanionTargetMismatch {
        handler: &'a HandlerSignature,
        access: &'a CompanionAccessTarget,
    },
    QuarantinedImportTarget,
    Missing,
}

pub(crate) enum MatchScrutineePatternInference {
    Uninferred,
    Inferred(Type),
    Ambiguous(Vec<String>),
}

impl<'a> FunctionLookup<'a> {
    pub(crate) fn found(self) -> Option<&'a FunctionSignature> {
        match self {
            Self::Found(function) => Some(function),
            Self::Ambiguous | Self::Missing => None,
        }
    }
}

impl FunctionSignature {
    pub(crate) fn declaration(&self) -> &Self {
        self.alias_declaration.as_deref().unwrap_or(self)
    }

    pub(crate) fn ty(&self) -> Type {
        match &self.variadic {
            Some(variadic) => Type::variadic_function(
                self.params.clone(),
                variadic.clone(),
                self.return_type.clone(),
                self.effects.clone(),
            ),
            None => Type::function(
                self.params.clone(),
                self.return_type.clone(),
                self.effects.clone(),
            ),
        }
    }
}

pub(crate) fn synthetic_handler_clause_function_name(handler: &str, operation: &str) -> String {
    format!(
        "__handler_{}${handler}_{}${operation}",
        handler.len(),
        operation.len()
    )
}

pub(crate) fn synthetic_handler_clause_function_target(
    module: Option<&str>,
    package: Option<&str>,
    handler: &str,
    operation: &str,
) -> String {
    synthetic_handler_clause_function_target_from_name(
        module,
        package,
        &synthetic_handler_clause_function_name(handler, operation),
    )
}

pub(crate) fn synthetic_handler_clause_function_target_from_name(
    module: Option<&str>,
    package: Option<&str>,
    function: &str,
) -> String {
    crate::standard_symbols::function_link_name(module, package, function, true)
}
