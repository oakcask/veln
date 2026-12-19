use super::{GroundArguments, GroundType, Type, TypeArgs};
use std::collections::{HashMap, HashSet};
use veln_ast::NodeId;
use veln_source::SourceSpan;

pub(crate) type FunctionKey = (Option<String>, Option<String>, String);
pub(crate) type CheckedCallTypes = HashMap<FunctionKey, FunctionCallTypes>;

#[derive(Default)]
pub(crate) struct FunctionCallTypes {
    // Final monotypes for omitted local patterns, after same-scope completion.
    pub(crate) completed_locals: HashMap<NodeId, GroundType>,
    pub(crate) state: HashMap<NodeId, GroundType>,
    pub(crate) pattern_bindings: HashMap<NodeId, GroundType>,
    #[cfg(feature = "typing-oracle")]
    pub(crate) selected_patterns:
        HashMap<NodeId, crate::typing_oracle::observations::SelectedPattern>,
    pub(crate) completed_expressions: HashMap<NodeId, GroundType>,
    pub(crate) float_operators: HashSet<NodeId>,
    pub(crate) equality_operands: HashMap<NodeId, GroundType>,
    pub(crate) row_calls: HashMap<NodeId, RowCallInstance>,
    pub(crate) generic: HashMap<NodeId, GenericCallInstance>,
    pub(crate) generic_values: HashMap<NodeId, GenericFunctionValueInstance>,
}

impl FunctionCallTypes {
    pub(crate) fn is_empty(&self) -> bool {
        #[cfg(feature = "typing-oracle")]
        if !self.selected_patterns.is_empty() {
            return false;
        }
        self.completed_locals.is_empty()
            && self.state.is_empty()
            && self.pattern_bindings.is_empty()
            && self.completed_expressions.is_empty()
            && self.float_operators.is_empty()
            && self.equality_operands.is_empty()
            && self.row_calls.is_empty()
            && self.generic.is_empty()
            && self.generic_values.is_empty()
    }
}

pub(crate) struct RowCallInstance {
    _admission: crate::types::admission::Admission,
    data: RowCallInstanceData,
}

#[derive(Clone)]
pub(crate) struct RowCallInstanceData {
    pub(crate) params: GroundArguments,
    pub(crate) variadic: Option<GroundType>,
    pub(crate) result: GroundType,
}

impl std::ops::Deref for RowCallInstance {
    type Target = RowCallInstanceData;
    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

#[derive(Clone)]
pub(crate) struct GenericCallInstance {
    _admission: crate::types::admission::Admission,
    data: GenericCallInstanceData,
}

#[derive(Clone)]
pub(crate) struct GenericCallInstanceData {
    pub(crate) lowering: crate::types::signatures::FunctionLowering,
    pub(crate) target_name: String,
    pub(crate) ordinary_arguments: GroundArguments,
    pub(crate) params: GroundArguments,
    pub(crate) result: GroundType,
    pub(crate) callsite: bool,
}

impl std::ops::Deref for GenericCallInstance {
    type Target = GenericCallInstanceData;
    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

#[derive(Clone)]
pub(crate) struct GenericFunctionValueInstance {
    pub(crate) target_name: String,
    pub(crate) ordinary_arguments: GroundArguments,
    pub(crate) ty: GroundType,
    pub(crate) callsite: bool,
}

impl GenericCallInstance {
    #[cfg(feature = "typing-oracle")]
    pub(crate) fn substitutions(&self) -> &crate::effect_rows::EffectRowSubstitutions {
        self._admission.rows()
    }
    // Groundness certifies representation only, not assignability, recursion,
    // effect admission or declaration ownership. The checker proves those first.
    pub(crate) fn try_new(
        admission: &crate::types::admission::Admission,
        function: &crate::types::FunctionSignature,
        ordinary_arguments: Vec<Type>,
        params: TypeArgs,
        result: Type,
    ) -> Result<Self, Type> {
        Ok(Self::admitted(
            GenericCallInstanceData::try_new(function, ordinary_arguments, params, result)?,
            admission,
        ))
    }

    pub(crate) fn admitted(
        data: GenericCallInstanceData,
        admission: &crate::types::admission::Admission,
    ) -> Self {
        Self {
            _admission: admission.clone(),
            data,
        }
    }
}

impl GenericCallInstanceData {
    pub(crate) fn try_new(
        function: &crate::types::FunctionSignature,
        ordinary_arguments: Vec<Type>,
        params: TypeArgs,
        result: Type,
    ) -> Result<Self, Type> {
        Ok(Self {
            lowering: function.lowering,
            target_name: function.target_name.clone(),
            ordinary_arguments: GroundArguments::try_from(ordinary_arguments)?,
            params: GroundArguments::try_from(params)?,
            result: GroundType::try_from(result)?,
            callsite: function.callsite,
        })
    }
}

impl RowCallInstance {
    #[cfg(feature = "typing-oracle")]
    pub(crate) fn substitutions(&self) -> &crate::effect_rows::EffectRowSubstitutions {
        self._admission.rows()
    }
    pub(crate) fn try_new(
        admission: &crate::types::admission::Admission,
        params: TypeArgs,
        variadic: Option<Type>,
        result: Type,
    ) -> Result<Self, Type> {
        Ok(Self {
            _admission: admission.clone(),
            data: RowCallInstanceData {
                params: GroundArguments::try_from(params)?,
                variadic: variadic.map(GroundType::try_from).transpose()?,
                result: GroundType::try_from(result)?,
            },
        })
    }
}

pub(crate) struct CallOrigin {
    /// A qualified standard-symbol route, not a source declaration or binding.
    #[cfg(feature = "typing-oracle")]
    pub(crate) runtime_declaration: bool,
    #[cfg(feature = "typing-oracle")]
    pub(crate) declaration_package: Option<String>,
    #[cfg(feature = "typing-oracle")]
    pub(crate) fixed_alias: Option<crate::typing_oracle::observations::FixedAlias>,
    #[cfg(feature = "typing-oracle")]
    pub(crate) schema_callable: Option<crate::typing_oracle::observations::SchemaCallable>,
    pub(crate) node_id: NodeId,
    pub(crate) span: SourceSpan,
    pub(crate) declaration_span: Option<SourceSpan>,
    pub(crate) symbol: String,
    pub(crate) effects: Vec<String>,
    pub(crate) refused_divisor_return: bool,
    pub(crate) schema_encode: bool,
}

#[derive(Clone)]
pub(crate) struct EffectUse {
    pub(crate) effect: String,
    pub(crate) node_id: NodeId,
    pub(crate) span: SourceSpan,
    pub(crate) kind: &'static str,
    pub(crate) symbol: String,
}

// Clones used by disposable lexical subsets keep declaration identity even
// when their local indices and alias-group numbers are remapped.
#[derive(Clone, Default)]
pub(crate) struct BindingIdentity(std::sync::Arc<()>);

impl PartialEq for BindingIdentity {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for BindingIdentity {}
impl PartialOrd for BindingIdentity {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for BindingIdentity {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        std::sync::Arc::as_ptr(&self.0).cmp(&std::sync::Arc::as_ptr(&other.0))
    }
}

#[cfg_attr(not(test), derive(Clone))]
pub(crate) struct Binding {
    pub(crate) identity: BindingIdentity,
    #[cfg(feature = "typing-oracle")]
    pub(crate) handler_parameter: Option<String>,
    pub(crate) name: String,
    pub(crate) ty: Type,
    pub(crate) transparent_alias_group: Option<usize>,
    pub(crate) stable_record_root: Option<usize>,
    pub(crate) stable_place: Option<usize>,
    pub(crate) type_origin: Option<TypeOrigin>,
    pub(crate) call_bound_effect_row: Option<String>,
    pub(crate) private_function_value: Option<FunctionKey>,
    // Present only on an unannotated, transparent single-name local alias.
    pub(crate) generic_scheme: Option<std::sync::Arc<crate::types::FunctionSignature>>,
    pub(crate) schema_encode_callable: bool,
    pub(crate) is_diagnosed_unknown: bool,
    // Private queries may retain a rejected initializer's diagnostic shape.
    // Reading that shape must not certify a result or signature constraint.
    pub(crate) private_recovery_only: super::ResultRecovery,
    // Selected-value signature eligibility survives local transport separately
    // from diagnostic recovery. None leaves ordinary local inference unchanged.
    pub(crate) private_selected_constraints: Option<super::ResultRecovery>,
    // Evaluation required before selecting this value. Keep it separate from
    // selected type evidence, and retain sparse paths through destructuring.
    pub(crate) selection_prefix_refusal: super::ResultRecovery,
    // A scratch binding whose initializer needs the private return fixed point.
    pub(crate) awaiting_private_return: bool,
    pub(crate) private_tail_prerequisites: super::BodyTailPrerequisites,
}

#[derive(Clone)]
pub(crate) struct TypeOrigin {
    pub(crate) node_id: NodeId,
    pub(crate) span: SourceSpan,
    pub(crate) declaration_span: Option<SourceSpan>,
    pub(crate) source: ExpectedTypeSource,
    pub(crate) message: &'static str,
}

#[cfg(test)]
thread_local! {
    static BINDING_CLONES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static MAX_SCOPED_BINDINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
impl Clone for Binding {
    fn clone(&self) -> Self {
        BINDING_CLONES.set(BINDING_CLONES.get() + 1);
        Self {
            identity: self.identity.clone(),
            #[cfg(feature = "typing-oracle")]
            handler_parameter: self.handler_parameter.clone(),
            name: self.name.clone(),
            ty: self.ty.clone(),
            transparent_alias_group: self.transparent_alias_group,
            stable_record_root: self.stable_record_root,
            stable_place: self.stable_place,
            type_origin: self.type_origin.clone(),
            call_bound_effect_row: self.call_bound_effect_row.clone(),
            private_function_value: self.private_function_value.clone(),
            generic_scheme: self.generic_scheme.clone(),
            schema_encode_callable: self.schema_encode_callable,
            is_diagnosed_unknown: self.is_diagnosed_unknown,
            private_recovery_only: self.private_recovery_only.clone(),
            private_selected_constraints: self.private_selected_constraints.clone(),
            selection_prefix_refusal: self.selection_prefix_refusal.clone(),
            awaiting_private_return: self.awaiting_private_return,
            private_tail_prerequisites: self.private_tail_prerequisites.clone(),
        }
    }
}

#[cfg(test)]
pub(crate) fn reset_binding_clone_count() {
    BINDING_CLONES.set(0);
    MAX_SCOPED_BINDINGS.set(0);
}

#[cfg(test)]
pub(crate) fn binding_clone_count() -> usize {
    BINDING_CLONES.get()
}

#[cfg(test)]
pub(crate) fn record_scoped_binding_count(count: usize) {
    MAX_SCOPED_BINDINGS.set(MAX_SCOPED_BINDINGS.get().max(count));
}

#[cfg(test)]
pub(crate) fn max_scoped_binding_count() -> usize {
    MAX_SCOPED_BINDINGS.get()
}

impl Binding {
    pub(crate) fn argument_refusal(&self) -> super::ValueRefusal {
        self.selection_prefix_refusal.refusal()
            | self.private_recovery_only.refusal()
            | self
                .private_selected_constraints
                .as_ref()
                .map_or(super::ValueRefusal::None, super::ResultRecovery::refusal)
    }

    pub(crate) fn new(name: String, ty: Type) -> Self {
        Self {
            identity: Default::default(),
            #[cfg(feature = "typing-oracle")]
            handler_parameter: None,
            name,
            ty,
            transparent_alias_group: None,
            stable_record_root: None,
            stable_place: None,
            type_origin: None,
            call_bound_effect_row: None,
            private_function_value: None,
            generic_scheme: None,
            schema_encode_callable: false,
            is_diagnosed_unknown: false,
            private_recovery_only: Default::default(),
            private_selected_constraints: None,
            selection_prefix_refusal: Default::default(),
            awaiting_private_return: false,
            private_tail_prerequisites: Default::default(),
        }
    }

    pub(crate) fn builtin_callsite() -> Self {
        Self {
            identity: Default::default(),
            #[cfg(feature = "typing-oracle")]
            handler_parameter: None,
            name: "callsite".to_string(),
            ty: Type::source_location(),
            transparent_alias_group: None,
            stable_record_root: None,
            stable_place: None,
            type_origin: None,
            call_bound_effect_row: None,
            private_function_value: None,
            generic_scheme: None,
            schema_encode_callable: false,
            is_diagnosed_unknown: false,
            private_recovery_only: Default::default(),
            private_selected_constraints: None,
            selection_prefix_refusal: Default::default(),
            awaiting_private_return: false,
            private_tail_prerequisites: Default::default(),
        }
    }

    pub(crate) fn private_function_value(name: String, ty: Type, target: FunctionKey) -> Self {
        Self {
            identity: Default::default(),
            #[cfg(feature = "typing-oracle")]
            handler_parameter: None,
            name,
            ty,
            transparent_alias_group: None,
            stable_record_root: None,
            stable_place: None,
            type_origin: None,
            call_bound_effect_row: None,
            private_function_value: Some(target),
            generic_scheme: None,
            schema_encode_callable: false,
            is_diagnosed_unknown: false,
            private_recovery_only: Default::default(),
            private_selected_constraints: None,
            selection_prefix_refusal: Default::default(),
            awaiting_private_return: false,
            private_tail_prerequisites: Default::default(),
        }
    }

    pub(crate) fn diagnosed_unknown(name: String, ty: Type) -> Self {
        Self {
            identity: Default::default(),
            #[cfg(feature = "typing-oracle")]
            handler_parameter: None,
            name,
            ty,
            transparent_alias_group: None,
            stable_record_root: None,
            stable_place: None,
            type_origin: None,
            call_bound_effect_row: None,
            private_function_value: None,
            generic_scheme: None,
            schema_encode_callable: false,
            is_diagnosed_unknown: true,
            private_recovery_only: Default::default(),
            private_selected_constraints: None,
            selection_prefix_refusal: Default::default(),
            awaiting_private_return: false,
            private_tail_prerequisites: Default::default(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct ExpectedType {
    pub(crate) ty: Type,
    pub(crate) source: ExpectedTypeSource,
    pub(crate) origin_node_id: NodeId,
    pub(crate) origin_span: Option<SourceSpan>,
    pub(crate) declaration_span: Option<SourceSpan>,
    pub(crate) origin_message: &'static str,
}

#[derive(Clone, Copy)]
pub(crate) enum ExpectedTypeSource {
    DeclaredReturn,
    DeclaredParameter,
    SchemaEncodeParameter,
    LocalAnnotation,
    Inferred,
    AdmittedAggregate,
    ImplicitUnitFallback,
    Unknown,
}

impl ExpectedTypeSource {
    pub(crate) fn as_type_source(self) -> &'static str {
        match self {
            Self::DeclaredReturn => "declared_return",
            Self::DeclaredParameter => "declared_parameter",
            Self::SchemaEncodeParameter => "declared_parameter",
            Self::LocalAnnotation => "local_annotation",
            Self::Inferred | Self::AdmittedAggregate | Self::ImplicitUnitFallback => {
                "inferred_expression"
            }
            Self::Unknown => "unknown",
        }
    }

    pub(crate) fn as_hole_source(self) -> &'static str {
        match self {
            Self::DeclaredReturn
            | Self::DeclaredParameter
            | Self::SchemaEncodeParameter
            | Self::LocalAnnotation => "declared",
            Self::Inferred | Self::AdmittedAggregate | Self::ImplicitUnitFallback => "inferred",
            Self::Unknown => "unknown",
        }
    }
}
