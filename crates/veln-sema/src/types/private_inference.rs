#[cfg(test)]
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use veln_ast::{
    BodyLine, BodyLineKind, DictEntry, Expr, ExprKind, Function, FunctionKind, IfBranch, MatchArm,
    Pattern, PatternKind, PublicAliasKind, RecordField, SurfaceModule, UseDecl, Visibility,
};

use crate::adt::descriptors::{AdtConstructor, AdtPayloadType};
use crate::adt::registry::{AdtRegistry, ConstructorLookup};
use crate::adt::{type_operations as adt, unification};
use crate::name_recovery::{normal_use_decls, public_alias_has_invalid_target_leaf};
use crate::semantic_model::{Binding, FunctionKey, Type};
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
mod independent_shapes;
mod public_aliases;
use independent_shapes::IndependentArgumentShapes;
mod orchestration;
mod pattern_inference;
mod reference_discovery;
mod schema_inference;
mod scoped_body_inference;

pub(crate) use aggregate_inference::*;
pub(crate) use aliases_and_bindings::*;
pub(crate) use call_inference::*;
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
pub(crate) use public_aliases::*;
pub(crate) use reference_discovery::*;
use schema_inference::infer_private_schema_type;
pub(crate) use scoped_body_inference::*;

fn valid_value_binding_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
}

type FunctionAstMap<'a> = BTreeMap<FunctionKey, &'a Function>;
#[derive(Clone, Default)]
pub(crate) struct FunctionSignatureMap {
    signatures: BTreeMap<FunctionKey, FunctionSignature>,
    explicit_calls: std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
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
