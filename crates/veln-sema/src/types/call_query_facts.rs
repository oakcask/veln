mod row_comparisons;
pub(crate) use row_comparisons::replay_row_comparisons;

use std::collections::HashMap;

use veln_ast::Expr;
use veln_source::{SourcePath, SourceSpan};

use crate::semantic_model::{GroundArguments, GroundType, Type, TypeArgs};

// Shared query snapshots belong to the type facts, not to the resolution
// routines that build them. Consumers retain these facts without depending on
// a resolver or constructing another TypeEnvironment.

// Declaration and owner facts are built before private signature and effect
// inference and shared immutably after publication.
#[derive(Clone, Default)]
pub(crate) struct ExplicitCallTypes {
    pub(crate) cyclic_effect_arguments: std::sync::Arc<CyclicEffectArguments>,
    pub(crate) calls: HashMap<ExplicitCallSite, ExplicitCallType>,
    pub(crate) arguments: HashMap<ExplicitCallSite, GroundArguments>,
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
    // Tuple anchors use the full first-argument range: nested piped inputs
    // can share a start offset without being the same call occurrence.
    row_comparison_end: Option<usize>,
}

impl ExplicitCallSite {
    // Ordered declaration starts support logarithmic source-owner lookup. The
    // containment check still validates package, module and complete row range.
    pub(in crate::types) fn function_start(function: &veln_ast::Function) -> Self {
        Self {
            package: function.package_name.clone(),
            module: function.module_name.clone(),
            file: function.span.file.clone(),
            offset: function.span.start.offset,
            row_comparison_end: None,
        }
    }

    pub(in crate::types) fn is_in_function(&self, function: &veln_ast::Function) -> bool {
        self.package == function.package_name
            && self.module == function.module_name
            && self.file == function.span.file
            && function.span.start.offset <= self.offset
            && self.offset < function.span.end.offset
            && self
                .row_comparison_end
                .is_none_or(|end| end <= function.span.end.offset)
    }

    pub(in crate::types) fn row_comparison(
        expr: &Expr,
        module: Option<&str>,
        package: Option<&str>,
    ) -> Self {
        let mut site = Self::new(expr, module, package);
        site.row_comparison_end = Some(expr.span.end.offset);
        site
    }

    pub(crate) fn new(callee: &Expr, module: Option<&str>, package: Option<&str>) -> Self {
        Self {
            package: package.map(str::to_owned),
            module: module.map(str::to_owned),
            file: callee.span.file.clone(),
            offset: callee.span.start.offset,
            row_comparison_end: None,
        }
    }
}

// Diagnostic checking may retain incomplete written argument structure. It
// cannot enter the shared query index without the checked conversion below.
#[derive(Clone)]
pub(crate) struct ExplicitCallShape {
    pub(crate) target_name: String,
    pub(crate) params: TypeArgs,
    pub(crate) result: Type,
    pub(crate) call_bound_row: Option<String>,
    pub(crate) recursive_instance_accepted: bool,
}

#[derive(Clone)]
pub(crate) struct ExplicitCallType {
    pub(crate) target_name: String,
    pub(crate) params: GroundArguments,
    pub(crate) result: GroundType,
    pub(crate) call_bound_row: Option<String>,
    // Representation completeness does not prove invocation admission.
    pub(crate) recursive_instance_accepted: bool,
}

impl TryFrom<ExplicitCallShape> for ExplicitCallType {
    type Error = Type;

    fn try_from(shape: ExplicitCallShape) -> Result<Self, Self::Error> {
        Ok(Self {
            target_name: shape.target_name,
            params: GroundArguments::try_from(shape.params)?,
            result: GroundType::try_from(shape.result)?,
            call_bound_row: shape.call_bound_row,
            recursive_instance_accepted: shape.recursive_instance_accepted,
        })
    }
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
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct CyclicEffectArgument {
    pub(crate) expected: Type,
    pub(crate) actual: Type,
    // Some identifies an atomic tuple of one row call's real comparisons.
    pub(crate) row: Option<String>,
}

pub(crate) type CyclicEffectArguments = HashMap<ExplicitCallSite, Vec<CyclicEffectArgument>>;

#[derive(Clone, Default)]
pub(crate) struct EffectArgumentObservations {
    pub(crate) arguments: CyclicEffectArguments,
}

impl EffectArgumentObservations {
    pub(in crate::types) fn recurrent_failures(
        mut self,
        candidates: &[(ExplicitCallSite, CyclicEffectArgument)],
        adts: &crate::adt::registry::AdtRegistry,
    ) -> Self {
        let mut by_site = HashMap::<_, Vec<_>>::new();
        for (site, argument) in candidates {
            by_site.entry(site).or_default().push(argument);
        }
        self.arguments.retain(|site, arguments| {
            let Some(candidates) = by_site.get(site) else {
                return false;
            };
            arguments.retain(|argument| {
                argument.rejects(adts)
                    && candidates.iter().any(|candidate| {
                        candidate.row == argument.row
                            && candidate.expected == argument.expected
                            && same_callable_shape(&candidate.actual, &argument.actual)
                    })
            });
            !arguments.is_empty()
        });
        self
    }

    // A witness is collateral only if its own comparison recovers (or its
    // ordinary context is no longer applicable), not merely if propagation
    // settles with that same invocation still rejected.
    pub(in crate::types) fn recovers_candidates(
        &self,
        candidates: &[(ExplicitCallSite, CyclicEffectArgument)],
        adts: &crate::adt::registry::AdtRegistry,
    ) -> bool {
        !candidates.iter().any(|(site, witness)| {
            self.arguments.get(site).is_some_and(|arguments| {
                arguments.iter().any(|argument| {
                    argument.row == witness.row
                        && argument.expected == witness.expected
                        && same_callable_shape(&argument.actual, &witness.actual)
                        && argument.rejects(adts)
                })
            })
        })
    }

    // Every applicable comparison released since the session's origin must
    // still recover, not just the witnesses removed in this epoch. Otherwise
    // provisional effects can sustain an earlier rejection along positive paths.
    // Walk the probe's observed sites, not the whole origin map: dependency-local
    // release must remain local even after several successful release epochs.
    pub(in crate::types) fn preserves_releases(
        &self,
        origin: &CyclicEffectArguments,
        retained: &CyclicEffectArguments,
        adts: &crate::adt::registry::AdtRegistry,
    ) -> bool {
        self.arguments.iter().all(|(site, arguments)| {
            let Some(original) = origin.get(site) else {
                return true;
            };
            let retained = retained.get(site).map_or(&[][..], Vec::as_slice);
            !original.iter().any(|witness| {
                !retained.contains(witness)
                    && arguments.iter().any(|argument| {
                        argument.row == witness.row
                            && argument.expected == witness.expected
                            && same_callable_shape(&argument.actual, &witness.actual)
                            && argument.rejects(adts)
                    })
            })
        })
    }

    // Release may restore independently required effects and private types.
    // Preserve the stabilized real failures, not whole effect-vector equality:
    // turning one of these comparisons valid would choose another recursive
    // admission basin rather than remove collateral evidence.
    pub(in crate::types) fn preserves_failures(
        &self,
        baseline: &Self,
        adts: &crate::adt::registry::AdtRegistry,
    ) -> bool {
        baseline.arguments.iter().all(|(site, arguments)| {
            arguments
                .iter()
                .filter(|argument| argument.rejects(adts))
                .all(|before| {
                    self.arguments.get(site).is_some_and(|after| {
                        after.iter().any(|after| {
                            after.row == before.row
                                && after.expected == before.expected
                                && same_callable_shape(&after.actual, &before.actual)
                                && after.rejects(adts)
                        })
                    })
                })
        })
    }

    pub(in crate::types) fn extend(&mut self, other: Self) {
        for (site, arguments) in other.arguments {
            let retained = self.arguments.entry(site).or_default();
            for argument in arguments {
                if !retained.contains(&argument) {
                    retained.push(argument);
                }
            }
        }
    }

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
            .any(|o| o.row.is_none() && o.expected == *expected && o.actual == *actual)
        {
            observations.push(CyclicEffectArgument {
                expected: expected.clone(),
                actual: actual.clone(),
                row: None,
            });
        }
    }
}

impl ExplicitCallTypes {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cyclic_effect_argument(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        actual: &Type,
        module: Option<&str>,
        package: Option<&str>,
        rejects: impl FnMut(&Type) -> bool,
    ) -> Option<&Type> {
        cyclic_effect_argument(
            &self.cyclic_effect_arguments,
            expr,
            expected,
            actual,
            module,
            package,
            rejects,
        )
    }
}

// Shape equivalence ignores effects at every callable depth, including function
// inputs, results and variadic arguments. All ordinary structure, nominal
// identities and refinement facts remain exact, so private type snapshots are
// never mixed. Evidence keys and ordinary recursive-containment checks use this
// equivalence; it is not an assignability relation.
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
        ) => {
            same_argument_shapes(lp, rp)
                && same_optional_shape(lv.as_deref(), rv.as_deref())
                && same_callable_shape(lr, rr)
        }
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

fn same_argument_shapes(left: &TypeArgs, right: &TypeArgs) -> bool {
    left.ptr_eq(right)
        || (left.len() == right.len()
            && left
                .iter()
                .zip(right.iter())
                .all(|(l, r)| same_callable_shape(l, r)))
}

fn same_optional_shape(left: Option<&Type>, right: Option<&Type>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => same_callable_shape(left, right),
        (None, None) => true,
        _ => false,
    }
}

fn contains_callable(ty: &Type) -> bool {
    match ty {
        Type::Function { .. } => true,
        Type::Named { args, .. } | Type::VariantRefinement { args, .. } => {
            args.iter().any(contains_callable)
        }
        Type::Record(fields) => fields.iter().any(|(_, ty)| contains_callable(ty)),
        Type::Unknown | Type::InferenceSlot(_) | Type::RecoverySlot(_) => false,
    }
}

// Return only an observed failing comparison. Consumers supply their existing
// type relation (and nominal variance registry), then check the selected type
// normally. Combining nested effects into one synthetic type would erase the
// distinction between contravariant inputs and covariant results.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cyclic_effect_argument<'a>(
    arguments: &'a CyclicEffectArguments,
    expr: &Expr,
    expected: Option<&Type>,
    actual: &Type,
    module: Option<&str>,
    package: Option<&str>,
    mut rejects: impl FnMut(&Type) -> bool,
) -> Option<&'a Type> {
    if arguments.is_empty() {
        return None;
    }
    let expected = expected?;
    arguments
        .get(&ExplicitCallSite::new(expr, module, package))?
        .iter()
        .find(|witness| {
            witness.expected == *expected
                && same_callable_shape(actual, &witness.actual)
                && rejects(&witness.actual)
        })
        .map(|witness| &witness.actual)
}

#[cfg(test)]
mod release_tests;
