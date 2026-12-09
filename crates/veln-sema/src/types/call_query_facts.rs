use std::collections::HashMap;

use veln_ast::Expr;
use veln_source::{SourcePath, SourceSpan};

use crate::semantic_model::{Type, TypeArgs};

// Shared query snapshots belong to the type facts, not to the resolution
// routines that build them. Consumers retain these facts without depending on
// a resolver or constructing another TypeEnvironment.

// Declaration and owner facts are built before private signature and effect
// inference and shared immutably after publication.
#[derive(Clone, Default)]
pub(crate) struct ExplicitCallTypes {
    pub(crate) calls: HashMap<ExplicitCallSite, ExplicitCallType>,
    pub(crate) arguments: HashMap<ExplicitCallSite, Vec<Type>>,
    // Recovery keeps individually canonicalized written arguments (including
    // Unknown), separate from fully resolved substitutions and instance admission.
    pub(crate) recoverable_arguments: HashMap<ExplicitCallSite, Vec<Type>>,
    // The same immutable owner-validation snapshot feeds private type queries
    // and both effect collectors. Recovery types never stand in for this fact.
    pub(crate) local_annotations: std::sync::Arc<LocalAnnotationAcceptance>,
    // Nominal identity is available before effect inference. Keep one immutable
    // declaration snapshot for early body-return and call-site type queries;
    // annotation acceptance alone cannot recover owner-qualified effect labels.
    pub(crate) annotation_effects: std::sync::Arc<AnnotationEffectDeclarations>,
    pub(crate) inferred_declarations: std::collections::HashSet<crate::semantic_model::FunctionKey>,
    // Immutable caller/group identity shared by selection and call admission.
    pub(crate) recursive_callers:
        HashMap<crate::semantic_model::FunctionKey, RecursiveGenericCaller>,
    pub(crate) joint_schemes: HashMap<crate::semantic_model::FunctionKey, String>,
}

#[derive(Clone, Default)]
pub(crate) struct AnnotationEffectDeclarations {
    pub(crate) effects: Vec<super::signatures::EffectSignature>,
    pub(crate) companion_access_targets:
        std::collections::BTreeMap<String, super::signatures::CompanionAccessTarget>,
}

// The declaration owner, not an alias spelling, selects a recursive group.
#[derive(Clone)]
pub(crate) struct RecursiveGenericCaller {
    pub(crate) group: usize,
    pub(crate) parameters: Vec<String>,
}

// Source paths are package-relative, not globally unique. Use caller ownership
// for both insertion and lookup; a callee target cannot distinguish instances.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ExplicitCallSite {
    package: Option<String>,
    module: Option<String>,
    file: veln_source::SourcePath,
    offset: usize,
}

impl ExplicitCallSite {
    pub(crate) fn new(callee: &Expr, module: Option<&str>, package: Option<&str>) -> Self {
        Self {
            package: package.map(str::to_owned),
            module: module.map(str::to_owned),
            file: callee.span.file.clone(),
            offset: callee.span.start.offset,
        }
    }
}

#[derive(Clone)]
pub(crate) struct ExplicitCallType {
    pub(crate) target_name: String,
    pub(crate) params: TypeArgs,
    pub(crate) result: Type,
    pub(crate) call_bound_row: Option<String>,
    // False preserves the instance shape, not invocation or completion evidence.
    pub(crate) recursive_instance_accepted: bool,
}

// Owner and source occurrence identify the annotation, not its recovered type
// or any diagnostic emitted for it. Absence means this snapshot has no fact.
#[derive(Clone, Default)]
pub(crate) struct LocalAnnotationAcceptance {
    annotations: HashMap<AnnotationSite, bool>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct AnnotationSite {
    package: Option<String>,
    module: Option<String>,
    file: SourcePath,
    offset: usize,
}

impl AnnotationSite {
    fn new(span: &SourceSpan, module: Option<&str>, package: Option<&str>) -> Self {
        Self {
            package: package.map(str::to_owned),
            module: module.map(str::to_owned),
            file: span.file.clone(),
            offset: span.start.offset,
        }
    }
}

impl LocalAnnotationAcceptance {
    pub(crate) fn insert(
        &mut self,
        span: &SourceSpan,
        module: Option<&str>,
        package: Option<&str>,
        accepted: bool,
    ) {
        self.annotations
            .insert(AnnotationSite::new(span, module, package), accepted);
    }

    pub(crate) fn get(
        &self,
        span: &SourceSpan,
        module: Option<&str>,
        package: Option<&str>,
    ) -> Option<bool> {
        self.annotations
            .get(&AnnotationSite::new(span, module, package))
            .copied()
    }
}
