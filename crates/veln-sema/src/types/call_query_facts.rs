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
    pub(crate) cyclic_effect_arguments: std::sync::Arc<CyclicEffectArguments>,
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
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

// A comparison witness is scoped to one source occurrence AND its expected
// type. It is not a function signature or an invocation-effect requirement.
#[derive(Clone)]
pub(crate) struct CyclicEffectArgument {
    pub(crate) expected: Type,
    pub(crate) actual: Type,
}

pub(crate) type CyclicEffectArguments = HashMap<ExplicitCallSite, Vec<CyclicEffectArgument>>;

#[derive(Clone, Default)]
pub(crate) struct EffectArgumentObservations {
    pub(crate) arguments: CyclicEffectArguments,
}

impl EffectArgumentObservations {
    pub(crate) fn record(
        &mut self,
        expr: &Expr,
        expected: Option<&Type>,
        actual: &Type,
        module: Option<&str>,
        package: Option<&str>,
    ) {
        let Some(expected) = expected else {
            return;
        };
        if !contains_callable(expected) || !contains_callable(actual) {
            return;
        }
        let observations = self
            .arguments
            .entry(ExplicitCallSite::new(expr, module, package))
            .or_default();
        if !observations
            .iter()
            .any(|o| o.expected == *expected && o.actual == *actual)
        {
            observations.push(CyclicEffectArgument {
                expected: expected.clone(),
                actual: actual.clone(),
            });
        }
    }
}

impl ExplicitCallTypes {
    pub(crate) fn cyclic_effect_argument(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        actual: &Type,
        module: Option<&str>,
        package: Option<&str>,
    ) -> Option<&Type> {
        cyclic_effect_argument(
            &self.cyclic_effect_arguments,
            expr,
            expected,
            actual,
            module,
            package,
        )
    }
}

// A callable inside a transported aggregate can vary just like a bare
// callback. Keep the aggregate shape and nominal identities, and ignore only
// the outer effect set of each contained callable. Its parameters and return
// type are still exact: private-type snapshots cannot be mixed into a witness.
pub(crate) fn same_callable_shape(left: &Type, right: &Type) -> bool {
    match (left, right) {
        (
            Type::Function {
                params: lp,
                variadic: lv,
                return_type: lr,
                ..
            },
            Type::Function {
                params: rp,
                variadic: rv,
                return_type: rr,
                ..
            },
        ) => lp == rp && lv == rv && lr == rr,
        (Type::Record(left), Type::Record(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|((ln, lt), (rn, rt))| ln == rn && same_callable_shape(lt, rt))
        }
        (
            Type::Named {
                name: ln,
                identity: li,
                args: la,
            },
            Type::Named {
                name: rn,
                identity: ri,
                args: ra,
            },
        ) => ln == rn && li == ri && same_argument_shapes(la, ra),
        (
            Type::VariantRefinement {
                name: ln,
                identity: li,
                args: la,
                variants: lv,
                unresolved_alternatives: lu,
            },
            Type::VariantRefinement {
                name: rn,
                identity: ri,
                args: ra,
                variants: rv,
                unresolved_alternatives: ru,
            },
        ) => ln == rn && li == ri && lv == rv && lu == ru && same_argument_shapes(la, ra),
        _ => left == right,
    }
}

fn same_argument_shapes(left: &[Type], right: &[Type]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(l, r)| same_callable_shape(l, r))
}

fn contains_callable(ty: &Type) -> bool {
    match ty {
        Type::Function { .. } => true,
        Type::Named { args, .. } | Type::VariantRefinement { args, .. } => {
            args.iter().any(contains_callable)
        }
        Type::Record(fields) => fields.iter().any(|(_, ty)| contains_callable(ty)),
        Type::Unknown => false,
    }
}

// Call only for equal callable shapes. This unions comparison evidence, never
// invocation requirements, at corresponding aggregate paths.
pub(crate) fn union_callable_effects(target: &mut Type, source: &Type) -> bool {
    let mut changed = false;
    match (target, source) {
        (
            Type::Function {
                effects: target, ..
            },
            Type::Function {
                effects: source, ..
            },
        ) => {
            for effect in source {
                if !target.contains(effect) {
                    target.push(effect.clone());
                    changed = true;
                }
            }
        }
        (Type::Record(target), Type::Record(source)) => {
            for ((_, target), (_, source)) in target.iter_mut().zip(source) {
                changed |= union_callable_effects(target, source);
            }
        }
        (Type::Named { args: target, .. }, Type::Named { args: source, .. })
        | (
            Type::VariantRefinement { args: target, .. },
            Type::VariantRefinement { args: source, .. },
        ) => {
            for (target, source) in target.iter_mut().zip(source.iter()) {
                changed |= union_callable_effects(target, source);
            }
        }
        _ => {}
    }
    changed
}

pub(crate) fn cyclic_effect_argument<'a>(
    arguments: &'a CyclicEffectArguments,
    expr: &Expr,
    expected: Option<&Type>,
    actual: &Type,
    module: Option<&str>,
    package: Option<&str>,
) -> Option<&'a Type> {
    if arguments.is_empty() {
        return None;
    }
    let expected = expected?;
    arguments
        .get(&ExplicitCallSite::new(expr, module, package))?
        .iter()
        .find(|witness| {
            witness.expected == *expected && same_callable_shape(actual, &witness.actual)
        })
        .map(|witness| &witness.actual)
}
