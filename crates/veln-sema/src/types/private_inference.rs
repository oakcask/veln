#[cfg(test)]
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use veln_ast::{
    BodyLine, BodyLineKind, DictEntry, Expr, ExprKind, Function, FunctionKind, IfBranch, MatchArm,
    Pattern, PatternKind, RecordField, SurfaceModule, UseDecl, Visibility,
};

use crate::adt::descriptors::{AdtConstructor, AdtPayloadType};
use crate::adt::registry::{AdtRegistry, ConstructorLookup};
use crate::adt::{type_operations as adt, unification};
use crate::name_recovery::normal_use_decls;
use crate::semantic_model::{Binding, FunctionKey, Type, ValueRefusal};
use crate::type_syntax::parse_type_or_unknown;
use crate::types::record_scoped_binding_count;
use crate::types::signatures::{FunctionSignature, MatchScrutineePatternInference};
use crate::types::symbols::imported_use_for_path_in_owner;

mod aggregate_inference;
mod aliases_and_bindings;
mod call_inference;
mod call_site_resolution;
mod call_site_traversal;
mod callback_constraints;
mod callback_discovery;
mod control_flow_inference;
mod effect_argument_inference;
mod expected_children;
mod expression_inference;
mod expression_outcome;
use expression_outcome::{
    BodyTailPrerequisites, PrivateExprInference, RequiredInputs, private_constructor_constraints,
    private_payload_constraints,
};
mod independent_shapes;
use independent_shapes::IndependentArgumentShapes;
mod orchestration;
mod pattern_inference;
mod reference_discovery;
mod schema_inference;
mod scoped_body_inference;

use super::public_aliases::function_alias_declarations;
pub(crate) use aggregate_inference::*;
pub(crate) use aliases_and_bindings::*;
use call_inference::*;
pub(crate) use call_site_resolution::*;
pub(crate) use call_site_traversal::*;
pub(crate) use callback_constraints::*;
pub(crate) use callback_discovery::*;
pub(crate) use control_flow_inference::*;
pub(crate) use effect_argument_inference::*;
pub(crate) use expected_children::any_private_constraint_child;
pub(crate) use expression_inference::*;
pub(crate) use orchestration::*;
pub(crate) use pattern_inference::*;
pub(crate) use reference_discovery::*;
use schema_inference::infer_private_schema_type;
pub(crate) use scoped_body_inference::*;

fn valid_value_binding_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
}

type FunctionAstMap<'a> = BTreeMap<FunctionKey, &'a Function>;
type ArcEffectArgumentObservations =
    std::sync::Arc<std::sync::Mutex<super::call_query_facts::EffectArgumentObservations>>;

#[derive(Clone, Default)]
pub(crate) struct FunctionSignatureMap {
    signatures: BTreeMap<FunctionKey, FunctionSignature>,
    body_return_reads: Option<BodyReturnReads>,
    // Only body-return replay withholds unproved results. A withheld read
    // cannot synthesize a value, but is not itself a divisor error.
    withheld_body_returns: BTreeSet<FunctionKey>,
    effect_observations: Option<ArcEffectArgumentObservations>,
    cyclic_effect_arguments: std::sync::Arc<super::call_query_facts::CyclicEffectArguments>,
    explicit_calls: std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
}

impl FunctionSignatureMap {
    fn result_refusal(&self, signature: &FunctionSignature) -> ValueRefusal {
        let declaration = signature.declaration();
        if declaration.refused_divisor_return {
            ValueRefusal::ZeroDivisor
        } else if !self.withheld_body_returns.is_empty()
            && self.withheld_body_returns.contains(&(
                declaration.package_name.clone(),
                declaration.module_name.clone(),
                declaration.name.clone(),
            ))
        {
            ValueRefusal::Recovery
        } else {
            ValueRefusal::None
        }
    }

    // Call-site constraints retain written variant subsets, even when they
    // cover a single-constructor ADT. Resolving labels must not widen those
    // expected types into the base ADT during private signature recovery.
    fn canonicalize_annotation_effect_labels(
        &self,
        ty: &Type,
        uses: &[UseDecl],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Type {
        let canonicalize = |child: &Type| {
            self.canonicalize_annotation_effect_labels(child, uses, current_module, current_package)
        };
        let mut ty = ty.map_structure(&mut |child| canonicalize(child), &mut |alternatives| {
            alternatives
                .iter()
                .map(|(name, args, variant)| {
                    (
                        name.clone(),
                        args.iter().map(&canonicalize).collect(),
                        variant.clone(),
                    )
                })
                .collect()
        });
        if let Type::Function { effects, .. } = &mut ty {
            let declarations = &self.explicit_calls.annotation_effects;
            *effects = super::signature_collection::canonical_declared_effects(
                std::mem::take(effects),
                uses,
                &[],
                current_module,
                current_package,
                &declarations.effects,
                &declarations.companion_access_targets,
            );
        }
        ty
    }

    fn canonicalize_annotation_type(
        &self,
        ty: Type,
        uses: &[UseDecl],
        current_module: Option<&str>,
        current_package: Option<&str>,
        adts: &AdtRegistry,
        type_parameters: Option<&super::TypeParameterIdentityContext<'_>>,
    ) -> Type {
        super::signature_collection::canonicalize_type_effects_with_context(
            ty,
            uses,
            &[],
            current_module,
            current_package,
            &self.explicit_calls.annotation_effects.effects,
            adts,
            &self
                .explicit_calls
                .annotation_effects
                .companion_access_targets,
            type_parameters,
        )
    }
}

impl std::ops::Deref for FunctionSignatureMap {
    type Target = BTreeMap<FunctionKey, FunctionSignature>;
    fn deref(&self) -> &Self::Target {
        &self.signatures
    }
}

impl std::ops::DerefMut for FunctionSignatureMap {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.signatures
    }
}
type FunctionReturnMap = BTreeMap<FunctionKey, Type>;
type PrivateSlotOmissions = (Vec<bool>, bool);
type PrivateSlotMap = BTreeMap<FunctionKey, PrivateSlotOmissions>;
type PrivateReferenceMap = BTreeMap<FunctionKey, BTreeSet<FunctionKey>>;

fn function_ast_map(module: &SurfaceModule) -> FunctionAstMap<'_> {
    module
        .functions
        .iter()
        .filter_map(|function| {
            Some((
                (
                    function.package_name.clone(),
                    function.module_name.clone(),
                    function.name.clone()?,
                ),
                function,
            ))
        })
        .collect()
}

pub(super) fn function_signature_params(
    function: &veln_ast::Function,
) -> (Vec<Type>, Option<Type>) {
    let mut params = Vec::new();
    let mut variadic = None;
    for param in &function.params {
        let ty = parse_type_or_unknown(param.ty.as_deref());
        if param.is_variadic {
            variadic = Some(ty);
        } else {
            params.push(ty);
        }
    }
    (params, variadic)
}
