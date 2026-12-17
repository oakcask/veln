//! Observations belong to one final body check. They are never lowering inputs.
use crate::adt::{
    descriptors::{AdtConstructor, AdtPayloadType, AdtVariantKind},
    registry::AdtRegistry,
};
use crate::semantic_model::{CallOrigin, FunctionCallTypes, GroundType, Type};
use crate::types::{
    TypeEnvironment,
    admission::Admission,
    signatures::{ModuleValueIdentity, PublishedModuleValueSignature},
};
use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};
use veln_ast::{Expr, Function, NodeId, SurfaceModule};
use veln_source::SourcePath;

#[derive(Clone, Debug)]
pub struct ObservedType(pub(crate) GroundType);
impl ObservedType {
    pub(crate) fn ground(ty: &Type) -> Option<Self> {
        GroundType::try_from(ty.clone()).ok().map(Self)
    }
    pub fn display_name(&self) -> String {
        self.0.render()
    }
}

#[derive(Debug)]
pub struct Expression {
    pub expected: Option<ObservedType>,
    pub synthesized: Option<ObservedType>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Evidence {
    Accepted,
    Rejected,
    Recovery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declaration {
    Source(NodeId),
    External(usize),
    Prelude,
    Runtime,
}

#[derive(Debug)]
pub struct Decision {
    pub target: String,
    /// Selected declaration, never the expression ID of a local callee.
    pub declaration: Option<Declaration>,
    /// Public name selected on the source path, distinct from its terminal.
    pub fixed_alias: Option<String>,
    pub arity_matches: bool,
    pub admitted: bool,
    pub arguments: Vec<(NodeId, Evidence)>,
}

pub(crate) struct FixedAlias {
    name: String,
    id: NodeId,
    span: veln_source::SourceSpan,
    package: Option<String>,
}

impl FixedAlias {
    pub(crate) fn selected(function: &crate::types::signatures::FunctionSignature) -> Option<Self> {
        let terminal = function.alias_declaration.as_deref()?;
        if !terminal.type_parameters.is_empty() {
            return None;
        }
        Some(Self {
            name: function.name.clone(),
            id: terminal.node_id,
            span: terminal.span.clone(),
            package: terminal.package_name.clone(),
        })
    }
}

#[derive(Debug)]
pub struct Instance {
    pub types: Vec<ObservedType>,
    pub rows: Vec<(String, Vec<String>)>,
    pub result: ObservedType,
}

#[derive(Debug)]
pub struct SelectedConstructor {
    /// A construction context that guides the payload without fixing its type argument.
    pub projected: bool,
    /// The result was retained for Core, rather than only recorded during recovery.
    pub committed: bool,
    pub identity: String,
    pub type_name: String,
    pub variant: String,
    /// The selected source-less monomorphic payload declaration, if closed.
    pub runtime_payloads: Option<Vec<ObservedType>>,
    /// An unsubstituted source-less generic payload declaration.
    pub runtime_template: Option<RuntimeConstructorTemplate>,
    /// The source declaration behind a selected prelude alias.
    pub alias_terminal: Option<String>,
    /// Closed declared input types at the selected nominal exposure.
    pub exposed_payloads: Option<Vec<ObservedType>>,
}

#[derive(Debug)]
pub struct RuntimeConstructorTemplate {
    pub arity: usize,
    pub payloads: Vec<Payload>,
}

/// Lookup outcome for one ordered handler entry, independent of argument admission.
pub enum HandlerEntryObservation {
    Selected(SelectedHandler),
    UnavailableSignature(EffectSignatureGap),
    Unselected(HandlerSelectionFailure),
}

pub enum HandlerSelectionFailure {
    Unresolved,
    PrivateCompanionTarget,
    QuarantinedImportTarget,
}

/// A selection succeeded, but no ground declaration signature is available.
pub enum EffectSignatureGap {
    Quarantined,
    IncompleteType,
}

impl EffectSignatureGap {
    pub(crate) fn for_signature(quarantined: bool) -> Self {
        if quarantined {
            Self::Quarantined
        } else {
            Self::IncompleteType
        }
    }
}

/// Declaration inputs for one selected entry of a handle expression.
pub struct SelectedHandler {
    pub target: String,
    pub effect: String,
    pub parameters: Vec<ObservedType>,
    pub retained: Vec<String>,
    pub admitted: bool,
}

impl SelectedHandler {
    pub(crate) fn from_signature(
        handler: &crate::types::signatures::HandlerSignature,
        admitted: bool,
    ) -> Option<Self> {
        Some(Self {
            target: handler.qualified_name.clone(),
            effect: handler.effect.clone(),
            parameters: handler
                .params
                .iter()
                .map(ObservedType::ground)
                .collect::<Option<_>>()?,
            retained: handler.effects.clone(),
            admitted,
        })
    }
}

#[derive(Debug)]
pub struct Performed {
    pub effect: String,
    pub name: String,
    pub parameters: Vec<ObservedType>,
    pub result: ObservedType,
    pub admitted: bool,
}

impl Performed {
    pub(crate) fn resolved(
        effect: &str,
        operation: &crate::types::signatures::EffectOperationSignature,
        admitted: bool,
    ) -> Option<Self> {
        Some(Self {
            effect: effect.to_owned(),
            name: operation.name.clone(),
            parameters: operation
                .params
                .iter()
                .map(ObservedType::ground)
                .collect::<Option<_>>()?,
            result: ObservedType::ground(&operation.return_type)?,
            admitted,
        })
    }
}

fn schema_record(ty: &Type) -> Option<ObservedType> {
    match ty {
        Type::Record(_) => ObservedType::ground(ty),
        _ => None,
    }
}

fn schema_payload(ty: &Type, wrapper: &str) -> Option<ObservedType> {
    match ty {
        Type::Named { name, args, .. } if name == wrapper => schema_record(args.first()?),
        _ => None,
    }
}

/// Resolved schema helper inputs before applying an expression's result wrapper.
#[derive(Debug)]
pub enum SchemaShape {
    BinaryDecode(ObservedType),
    BinaryEncode(ObservedType),
    NeutralEncode(ObservedType),
    Validate {
        erased: ObservedType,
        refined: ObservedType,
    },
}

#[derive(Debug)]
pub struct SchemaOperation {
    pub identity: String,
    pub shape: SchemaShape,
    pub admitted: bool,
}

impl SchemaOperation {
    pub(crate) fn resolved(
        signature: &crate::types::signatures::FunctionSignature,
        admitted: bool,
    ) -> Option<Self> {
        use crate::types::signatures::{
            SCHEMA_DECODE_STEP_TARGET_PREFIX, SCHEMA_ENCODE_TARGET_PREFIX,
            SCHEMA_NEUTRAL_ENCODE_TARGET_PREFIX, SCHEMA_REFINEMENT_VALIDATE_TARGET_PREFIX,
        };
        let target = &signature.target_name;
        let (identity, shape) = if let Some(name) =
            target.strip_prefix(SCHEMA_DECODE_STEP_TARGET_PREFIX)
        {
            (
                name,
                SchemaShape::BinaryDecode(schema_payload(&signature.return_type, "DecodeStep")?),
            )
        } else if let Some(name) = target.strip_prefix(SCHEMA_ENCODE_TARGET_PREFIX) {
            (
                name,
                SchemaShape::BinaryEncode(schema_record(signature.params.first()?)?),
            )
        } else if let Some(name) = target.strip_prefix(SCHEMA_NEUTRAL_ENCODE_TARGET_PREFIX) {
            (
                name,
                SchemaShape::NeutralEncode(schema_record(signature.params.first()?)?),
            )
        } else {
            let name = target.strip_prefix(SCHEMA_REFINEMENT_VALIDATE_TARGET_PREFIX)?;
            (
                name,
                SchemaShape::Validate {
                    erased: schema_record(signature.params.first()?)?,
                    refined: schema_payload(&signature.return_type, "Result")?,
                },
            )
        };
        Some(Self {
            identity: identity.to_owned(),
            shape,
            admitted,
        })
    }
}

/// Record shape from the selected generated schema declaration, not from
/// the argument's synthesized type, context, or the call result.
#[derive(Clone, Debug)]
pub enum SchemaCallable {
    Codec {
        identity: String,
        direction: SchemaDirection,
        binary: bool,
        record: ObservedType,
    },
    RefinementValidator {
        identity: String,
        erased: ObservedType,
        refined: ObservedType,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum SchemaDirection {
    Decode,
    DecodeStep,
    Encode,
}

impl SchemaCallable {
    pub(crate) fn selected(
        signature: &crate::types::signatures::FunctionSignature,
    ) -> Option<Self> {
        use crate::types::signatures::SCHEMA_REFINEMENT_VALIDATE_TARGET_PREFIX;
        use crate::types::signatures::{
            SCHEMA_DECODE_STEP_TARGET_PREFIX, SCHEMA_DECODE_TARGET_PREFIX,
            SCHEMA_ENCODE_TARGET_PREFIX, SCHEMA_NEUTRAL_DECODE_TARGET_PREFIX,
            SCHEMA_NEUTRAL_ENCODE_TARGET_PREFIX,
        };
        use SchemaDirection::{Decode, DecodeStep, Encode};
        let signature = signature.declaration();
        if let Some(identity) = signature
            .target_name
            .strip_prefix(SCHEMA_REFINEMENT_VALIDATE_TARGET_PREFIX)
        {
            return Some(Self::RefinementValidator {
                identity: identity.into(),
                erased: schema_record(signature.params.first()?)?,
                refined: schema_payload(&signature.return_type, "Result")?,
            });
        }
        let (identity, direction, binary) = [
            (SCHEMA_DECODE_TARGET_PREFIX, Decode, true),
            (SCHEMA_DECODE_STEP_TARGET_PREFIX, DecodeStep, true),
            (SCHEMA_NEUTRAL_DECODE_TARGET_PREFIX, Decode, false),
            (SCHEMA_ENCODE_TARGET_PREFIX, Encode, true),
            (SCHEMA_NEUTRAL_ENCODE_TARGET_PREFIX, Encode, false),
        ]
        .into_iter()
        .find_map(|(prefix, direction, binary)| {
            Some((
                signature.target_name.strip_prefix(prefix)?,
                direction,
                binary,
            ))
        })?;
        let record = match direction {
            Decode => schema_payload(&signature.return_type, "Result")?,
            DecodeStep => schema_payload(&signature.return_type, "DecodeStep")?,
            Encode => schema_record(signature.params.first()?)?,
        };
        Some(Self::Codec {
            identity: identity.into(),
            direction,
            binary,
            record,
        })
    }
}

/// Selected source constructor at a qualified pattern, independent of its bindings.
#[derive(Clone, Debug)]
pub struct SelectedPattern {
    pub identity: String,
    pub variant: String,
}

impl SelectedPattern {
    pub(crate) fn resolved(
        constructor: AdtConstructor<'_>,
        registry: &AdtRegistry,
    ) -> Option<Self> {
        (constructor.variant.kind == AdtVariantKind::Source
            && registry.declaration_span(constructor.descriptor).is_some()
            && !registry.descriptor_is_quarantined(constructor.descriptor))
        .then(|| Self {
            identity: constructor.descriptor.identity(),
            variant: constructor.variant.name.clone(),
        })
    }
}

/// A resolved declaration from the finished publication environment, not
/// the inferred type or the written path of a reference expression.
pub struct ModuleValueRead {
    pub identity: ModuleValueIdentity,
    pub annotation: ObservedType,
}

pub enum SchemeAliasSource {
    Local(String),
    Public(String),
}

pub struct SchemeAliasTarget {
    pub declaration: Declaration,
    pub source: SchemeAliasSource,
}

#[derive(Default)]
pub struct Body {
    pub expressions: HashMap<NodeId, Expression>,
    /// Local value reads keyed by expression ID. The declaration key belongs
    /// to this module, not to a particular checker allocation or scope index.
    pub local_references: HashMap<NodeId, String>,
    /// Binding selected for a monomorphic local call, keyed by callee ID.
    /// Target identity does not imply admission or a standalone value read.
    pub local_targets: HashMap<NodeId, String>,
    /// The original declaration retained by an admitted local scheme alias.
    pub scheme_alias_bindings: HashMap<NodeId, Declaration>,
    /// Alias actually chosen by an explicit application, not an inference probe.
    pub scheme_alias_targets: HashMap<NodeId, SchemeAliasTarget>,
    /// Local or published source selected by a transparent scheme initializer.
    pub scheme_alias_initializers: HashMap<NodeId, SchemeAliasTarget>,
    /// Accepted written annotations, resolved in the caller before comparing any instance.
    pub resolved_type_arguments: HashMap<NodeId, Vec<ObservedType>>,
    /// Ground written let annotation resolved before checking its initializer.
    /// Keyed by initializer ID; its presence does not imply assignment admission.
    pub resolved_local_annotations: HashMap<NodeId, ObservedType>,
    /// Ground match-binding declarations retained for Core after admission.
    pub match_bindings: HashMap<NodeId, ObservedType>,
    pub selected_patterns: HashMap<NodeId, SelectedPattern>,
    /// Ground type of an omitted local completed by a later use and retained for Core.
    pub completed_locals: HashMap<NodeId, ObservedType>,
    pub prelude_helpers: HashMap<NodeId, String>,
    pub function_references: HashMap<NodeId, Declaration>,
    pub module_value_reads: HashMap<NodeId, ModuleValueRead>,
    pub value_instances: HashMap<NodeId, (Vec<ObservedType>, ObservedType)>,
    pub decisions: HashMap<NodeId, Decision>,
    pub constructors: HashMap<NodeId, SelectedConstructor>,
    pub performed: HashMap<NodeId, Performed>,
    pub operation_signature_gaps: HashMap<NodeId, EffectSignatureGap>,
    /// Final operation lookup error at this perform expression.
    pub operation_selection_failures: HashMap<u32, &'static str>,
    pub refused_operator_operands: BTreeSet<u32>,
    /// Integer operand diagnostic IDs retained at their final operand spans.
    pub refused_integer_operands: Vec<(&'static str, veln_source::SourceSpan)>,
    pub refused_pipeline_targets: BTreeSet<u32>,
    /// Final resolver diagnostics restricted to expression names: namespace and failure.
    pub blocked_selections: HashMap<u32, BTreeSet<(&'static str, &'static str)>>,
    pub handler_entries: HashMap<(NodeId, usize), HandlerEntryObservation>,
    pub schema_operations: HashMap<NodeId, SchemaOperation>,
    /// Final operation-target failure or selected schema without its helper.
    pub schema_selection_failures: HashMap<u32, &'static str>,
    pub schema_callables: HashMap<NodeId, SchemaCallable>,
    pub instances: HashMap<NodeId, Instance>,
    pub effects: HashMap<NodeId, Vec<String>>,
    pub parameters: Vec<Option<ObservedType>>,
    pub(crate) clause_parameters: Vec<(String, String, Option<ObservedType>)>,
    pub result: Option<ObservedType>,
    pub signature_effects: Vec<String>,
    pub declared_nominal_row: Option<DeclaredNominalRow>,
    pub failed: bool,
    declarations: Arc<Declarations>,
    observed_source: Option<(SourcePath, Option<String>)>,
    pub(crate) current_call: Option<NodeId>,
}

/// AST IDs are file-local and package-relative paths can collide. Check
/// the package and exact declaration span before emitting the selected slot.
#[derive(Default)]
struct Declarations(HashMap<(SourcePath, NodeId), Vec<DeclarationSite>>);

struct DeclarationSite {
    span: veln_source::SourceSpan,
    package: Option<String>,
    index: usize,
}

impl Declarations {
    fn selected(
        &self,
        id: NodeId,
        span: &veln_source::SourceSpan,
        package: Option<&str>,
    ) -> Option<usize> {
        let mut matches = self
            .0
            .get(&(span.file.clone(), id))?
            .iter()
            .filter(|site| &site.span == span && site.package.as_deref() == package);
        let picked = matches.next()?.index;
        matches.next().is_none().then_some(picked)
    }
}

impl Body {
    pub(crate) fn read_module_value(
        &mut self,
        expr: NodeId,
        value: PublishedModuleValueSignature<'_>,
    ) {
        self.module_value_reads.insert(
            expr,
            ModuleValueRead {
                identity: value.identity(),
                annotation: ObservedType(value.ty().clone()),
            },
        );
    }

    pub(crate) fn constructor(
        &mut self,
        id: NodeId,
        constructor: AdtConstructor<'_>,
        registry: &AdtRegistry,
        projected: bool,
    ) {
        let alias_terminal = selected_constructor_alias_terminal(constructor, registry);
        let exposed_payloads = alias_terminal
            .as_ref()
            .and_then(|_| closed_constructor_payloads(constructor));
        self.constructors.insert(
            id,
            SelectedConstructor {
                projected,
                committed: false,
                identity: constructor.descriptor.identity(),
                type_name: constructor.descriptor.type_name.clone(),
                variant: constructor.variant.name.clone(),
                runtime_payloads: runtime_constructor_payloads(constructor, registry),
                runtime_template: runtime_constructor_template(constructor, registry),
                alias_terminal,
                exposed_payloads,
            },
        );
    }

    pub(crate) fn expression(&mut self, expr: &Expr, expected: Option<&Type>, actual: &Type) {
        self.expressions.insert(
            expr.node_id,
            Expression {
                expected: expected.and_then(ObservedType::ground),
                synthesized: ObservedType::ground(actual),
            },
        );
    }

    fn source_declaration(
        &self,
        id: NodeId,
        span: &veln_source::SourceSpan,
        package: Option<&str>,
    ) -> Option<Declaration> {
        let index = self.declarations.selected(id, span, package)?;
        Some(
            if self
                .observed_source
                .as_ref()
                .is_none_or(|(file, owner)| file == &span.file && owner.as_deref() == package)
            {
                Declaration::Source(id)
            } else {
                Declaration::External(index)
            },
        )
    }

    fn declaration(&self, origin: &CallOrigin) -> Option<Declaration> {
        if origin.runtime_declaration {
            return Some(Declaration::Runtime);
        }
        let span = origin.declaration_span.as_ref()?;
        if let Some(declaration) =
            self.source_declaration(origin.node_id, span, origin.declaration_package.as_deref())
        {
            return Some(declaration);
        }
        let scheme =
            crate::prelude::source_less_scheme(std::slice::from_ref(&origin.symbol), None)?;
        (scheme.node_id == origin.node_id && &scheme.span == span).then_some(Declaration::Prelude)
    }

    pub(crate) fn scheme_declaration(
        &self,
        function: &crate::types::signatures::FunctionSignature,
    ) -> Option<Declaration> {
        let declaration = function.declaration();
        self.source_declaration(
            declaration.node_id,
            &declaration.span,
            declaration.package_name.as_deref(),
        )
    }

    pub(crate) fn reference(
        &mut self,
        expr: NodeId,
        id: NodeId,
        span: &veln_source::SourceSpan,
        package: Option<&str>,
    ) {
        if let Some(declaration) = self.source_declaration(id, span, package) {
            self.function_references.insert(expr, declaration);
        }
    }

    pub(crate) fn decision<'a>(
        &mut self,
        origin: &CallOrigin,
        arity_matches: bool,
        admission: Option<&Admission>,
        arguments: impl Iterator<Item = (&'a Expr, &'a Type, bool)>,
    ) {
        let Some(id) = self.current_call else { return };
        if let Some(callable) = &origin.schema_callable {
            self.schema_callables.insert(id, callable.clone());
        } else {
            self.schema_callables.remove(&id);
        }
        let arguments = arguments
            .map(|(arg, actual, valid)| {
                let status = if !crate::semantic_model::type_is_ground(actual) {
                    Evidence::Recovery
                } else if valid {
                    Evidence::Accepted
                } else {
                    Evidence::Rejected
                };
                (arg.node_id, status)
            })
            .collect();
        let fixed_alias = origin.fixed_alias.as_ref().and_then(|alias| {
            self.source_declaration(alias.id, &alias.span, alias.package.as_deref())
                .map(|terminal| (terminal, alias.name.clone()))
        });
        self.decisions.insert(
            id,
            Decision {
                target: origin.symbol.clone(),
                declaration: fixed_alias
                    .as_ref()
                    .map(|(terminal, _)| *terminal)
                    .or_else(|| self.declaration(origin)),
                fixed_alias: fixed_alias.map(|(_, name)| name),
                arity_matches,
                admitted: admission.is_some(),
                arguments,
            },
        );
    }

    pub(crate) fn observe_type_arguments(&mut self, callee: NodeId, types: Option<&[Type]>) {
        if let Some(types) = types.and_then(|ts| {
            ts.iter()
                .map(ObservedType::ground)
                .collect::<Option<Vec<_>>>()
        }) {
            self.resolved_type_arguments.insert(callee, types);
        } else {
            self.resolved_type_arguments.remove(&callee);
        }
    }

    pub(crate) fn finish(&mut self, checked: &FunctionCallTypes) {
        self.selected_patterns.extend(
            checked
                .selected_patterns
                .iter()
                .map(|(&id, p)| (id, p.clone())),
        );
        self.completed_locals.extend(
            checked
                .completed_locals
                .iter()
                .map(|(&id, ty)| (id, ObservedType(ty.clone()))),
        );
        self.match_bindings.extend(
            checked
                .pattern_bindings
                .iter()
                .map(|(&id, ty)| (id, ObservedType(ty.clone()))),
        );
        for (id, ty) in &checked.completed_expressions {
            if let Some(constructor) = self.constructors.get_mut(id) {
                constructor.committed = true;
            }
            self.expressions
                .entry(*id)
                .or_insert(Expression {
                    expected: None,
                    synthesized: None,
                })
                .synthesized = Some(ObservedType(ty.clone()));
        }
        for (&id, instance) in &checked.generic_values {
            let arguments = instance
                .ordinary_arguments
                .iter()
                .map(|t| ObservedType::ground(t).expect("committed argument"))
                .collect();
            self.value_instances
                .insert(id, (arguments, ObservedType(instance.ty.clone())));
        }
        for (&callee, instance) in &checked.row_calls {
            self.instances.insert(
                callee,
                Instance {
                    types: vec![],
                    rows: instance.substitutions().clone(),
                    result: ObservedType(instance.result.clone()),
                },
            );
        }
        for (&callee, instance) in &checked.generic {
            self.instances.insert(
                callee,
                Instance {
                    types: instance
                        .ordinary_arguments
                        .iter()
                        .map(|t| ObservedType::ground(t).expect("committed argument"))
                        .collect(),
                    rows: instance.substitutions().clone(),
                    result: ObservedType(instance.result.clone()),
                },
            );
        }
    }
}

/// The written callable type, before any selection against a caller.
pub struct PreludeScheme {
    pub binders: Vec<String>,
    pub effect_binder: Option<&'static str>,
    pub callable: ObservedType,
}

/// Only use this for a decision whose origin is `Declaration::Prelude`.
pub fn observe_prelude_scheme(symbol: &str) -> Option<PreludeScheme> {
    let declaration = crate::prelude::source_less_scheme(&[symbol.to_owned()], None)?;
    Some(PreludeScheme {
        binders: declaration
            .type_parameters
            .iter()
            .map(|binder| binder.name.clone())
            .collect(),
        effect_binder: crate::prelude::scheme_effect_binder(declaration),
        callable: ObservedType::ground(&declaration.ty())?,
    })
}

/// Declaration inputs only: the oracle derives variance and joins separately.
#[derive(Clone, Debug)]
pub struct SourceAdt {
    pub identity: String,
    pub parameters: Vec<String>,
    pub variants: Vec<(String, Vec<Payload>)>,
}

#[derive(Clone, Debug)]
pub enum Payload {
    Parameter(usize),
    Recursive,
    Concrete(ObservedType),
}

fn is_runtime_constructor(constructor: AdtConstructor<'_>, registry: &AdtRegistry) -> bool {
    let descriptor = constructor.descriptor;
    constructor.variant.kind == AdtVariantKind::Source
        && descriptor.package_name.is_none()
        && descriptor.module_name.is_none()
        && descriptor.nominal_identity.is_none()
        && registry.declaration_span(descriptor).is_none()
        && !registry.descriptor_is_quarantined(descriptor)
}

fn runtime_constructor_payloads(
    constructor: AdtConstructor<'_>,
    registry: &AdtRegistry,
) -> Option<Vec<ObservedType>> {
    if !constructor.descriptor.type_parameters.is_empty()
        || !is_runtime_constructor(constructor, registry)
    {
        return None;
    }
    closed_constructor_payloads(constructor)
}

fn runtime_constructor_template(
    constructor: AdtConstructor<'_>,
    registry: &AdtRegistry,
) -> Option<RuntimeConstructorTemplate> {
    let arity = constructor.descriptor.type_parameters.len();
    if arity == 0 || !is_runtime_constructor(constructor, registry) {
        return None;
    }
    Some(RuntimeConstructorTemplate {
        arity,
        payloads: constructor
            .variant
            .payload_fields
            .iter()
            .map(|field| payload_template(&field.ty))
            .collect::<Option<_>>()?,
    })
}

fn payload_template(ty: &AdtPayloadType) -> Option<Payload> {
    Some(match ty {
        AdtPayloadType::TypeParameter(i) => Payload::Parameter(*i),
        AdtPayloadType::SelfType => Payload::Recursive,
        AdtPayloadType::Concrete(ty) => Payload::Concrete(ObservedType::ground(ty)?),
    })
}

fn closed_constructor_payloads(constructor: AdtConstructor<'_>) -> Option<Vec<ObservedType>> {
    constructor
        .variant
        .payload_fields
        .iter()
        .map(|field| match &field.ty {
            AdtPayloadType::Concrete(ty) => ObservedType::ground(ty),
            AdtPayloadType::TypeParameter(_) | AdtPayloadType::SelfType => None,
        })
        .collect()
}

fn selected_constructor_alias_terminal(
    constructor: AdtConstructor<'_>,
    registry: &AdtRegistry,
) -> Option<String> {
    let selected = constructor.descriptor;
    if !selected.has_standard_prelude_origin()
        || constructor.variant.kind != AdtVariantKind::Source
        || !selected.type_parameters.is_empty()
        || registry.descriptor_is_quarantined(selected)
    {
        return None;
    }
    let terminal = registry.terminal_descriptor_for_alias(selected)?;
    registry.declaration_span(terminal)?;
    let identity = terminal.identity();
    (!registry.descriptor_is_quarantined(terminal) && identity != selected.identity())
        .then_some(identity)
}

fn source_adt(environment: &TypeEnvironment, decl: &veln_ast::TypeDecl) -> Option<SourceAdt> {
    let registry = &environment.adts;
    let adt = registry.unique_descriptor_for_type_path(
        decl.name.as_deref()?,
        decl.params.len(),
        decl.module_name.as_deref(),
        &[],
    )?;
    if registry.declaration_span(adt) != Some(&decl.span)
        || registry.descriptor_is_quarantined(adt)
        || adt.variants.is_empty()
        || adt.variants.len() != decl.variants.len()
    {
        return None;
    }
    let mut variants = Vec::with_capacity(adt.variants.len());
    for (variant, syntax) in adt.variants.iter().zip(&decl.variants) {
        if variant.kind != AdtVariantKind::Source
            || variant.name != *syntax.name.as_ref()?
            || variant.payload_fields.len() != syntax.fields.len()
            || !matches!(
                registry.variant_for_descriptor(adt, &variant.name),
                crate::adt::registry::VariantLookup::Found(_)
            )
        {
            return None;
        }
        let payloads = variant
            .payload_fields
            .iter()
            .map(|field| payload_template(&field.ty))
            .collect::<Option<_>>()?;
        variants.push((variant.name.clone(), payloads));
    }
    Some(SourceAdt {
        identity: adt.identity(),
        parameters: adt.type_parameters.clone(),
        variants,
    })
}

/// Keep bodies in declaration order, including anonymous and duplicate declarations.
pub fn observe(module: &SurfaceModule) -> Vec<Body> {
    observe_module(module).1
}

/// A closed written row whose nominal labels resolve in the declaration owner.
pub struct DeclaredNominalRow {
    pub builtin: Vec<String>,
    pub nominal: Vec<String>,
}

fn declared_nominal_row(
    environment: &TypeEnvironment,
    function: &Function,
    signature_effects: &[String],
) -> Option<DeclaredNominalRow> {
    if function.effect_binder.is_some() {
        return None;
    }
    let mut builtin = BTreeSet::new();
    let mut nominal = BTreeSet::new();
    for label in function.effects.as_ref()? {
        if label.starts_with("...") {
            return None;
        }
        if crate::effects::KNOWN_EFFECT_LABELS.contains(&label.as_str()) {
            builtin.insert(label.clone());
        } else {
            let segments = label.split("::").map(str::to_owned).collect::<Vec<_>>();
            let effect = environment.user_effect_path_in_owner(
                &segments,
                function.module_name.as_deref(),
                function.package_name.as_deref(),
            )?;
            if crate::effects::KNOWN_EFFECT_LABELS.contains(&effect.qualified_name.as_str()) {
                return None;
            }
            nominal.insert(effect.qualified_name.clone());
        }
    }
    // The finalized declaration may include effects not written in the row.
    // Those additions are not evidence of a fully written closed row.
    let observed = signature_effects.iter().collect::<BTreeSet<_>>();
    let resolved = builtin.iter().chain(&nominal).collect::<BTreeSet<_>>();
    (!nominal.is_empty() && observed == resolved).then(|| DeclaredNominalRow {
        builtin: builtin.into_iter().collect(),
        nominal: nominal.into_iter().collect(),
    })
}

/// Signature inputs for a selected function outside the observed source.
pub struct ExternalSignature {
    pub index: usize,
    pub parameters: Vec<Option<ObservedType>>,
    pub result: ObservedType,
    pub effects: Vec<String>,
    pub declared_nominal_row: Option<DeclaredNominalRow>,
}

/// A checked handler clause, not a callable declaration.
pub struct Clause {
    pub effect: String,
    pub operation: String,
    pub result: ObservedType,
    pub body: Body,
}

impl Clause {
    pub fn parameters(&self) -> impl Iterator<Item = (&str, &str, Option<&ObservedType>)> {
        self.body
            .clause_parameters
            .iter()
            .map(|(key, name, ty)| (key.as_str(), name.as_str(), ty.as_ref()))
    }
}

/// A local check against a module value's closed annotation, not publication.
pub struct Initializer {
    pub result: ObservedType,
    pub body: Body,
}

pub struct SourceObservation {
    pub types: Vec<SourceAdt>,
    pub bodies: Vec<(usize, Body)>,
    pub external: Vec<ExternalSignature>,
    pub clauses: HashMap<NodeId, Clause>,
    pub initializers: HashMap<NodeId, Initializer>,
}

/// Collect declarations and bodies from one resolved environment.
pub fn observe_module(module: &SurfaceModule) -> (Vec<SourceAdt>, Vec<Body>) {
    let observed = observe_source(module);
    (
        observed.types,
        observed.bodies.into_iter().map(|(_, body)| body).collect(),
    )
}

/// Check only bodies from `file` when supplied. Declaration resolution still
/// uses the complete loaded project, never a per-file reconstruction.
pub fn observe_source(module: &SurfaceModule) -> SourceObservation {
    crate::name_recovery::with_import_classification(module, || {
        PreparedObservation::new(module).source(None)
    })
}

/// A source path relative to its actual package, not to the consumer.
pub type OwnedSource<'a> = (&'a SourcePath, Option<&'a str>);

/// Stream separate source batches without rebuilding the project's type environment.
pub fn observe_project_sources<'a, E>(
    module: &SurfaceModule,
    sources: impl IntoIterator<Item = OwnedSource<'a>>,
    mut emit: impl FnMut(OwnedSource<'a>, SourceObservation) -> Result<(), E>,
) -> Result<(), E> {
    crate::name_recovery::with_import_classification(module, || {
        let mut prepared = PreparedObservation::new(module);
        for source in sources {
            emit(source, prepared.source(Some(source)))?;
        }
        Ok(())
    })
}

struct PreparedObservation<'a> {
    module: &'a SurfaceModule,
    environment: TypeEnvironment,
    declarations: Arc<Declarations>,
    types: Vec<SourceAdt>,
    interner: crate::analysis::VariantDiagnosticInterner,
    functions_by_file: HashMap<OwnedSource<'a>, Vec<usize>>,
    handlers_by_file: HashMap<OwnedSource<'a>, Vec<usize>>,
    values_by_file: HashMap<OwnedSource<'a>, Vec<usize>>,
}

impl<'a> PreparedObservation<'a> {
    fn new(module: &'a SurfaceModule) -> Self {
        let mut environment = TypeEnvironment::from_module(module);
        let mut interner = crate::analysis::VariantDiagnosticInterner::default();
        if !module.module_values.is_empty() {
            crate::analysis::check_module_values(module, &mut environment, &mut interner);
        }
        let mut declarations = Declarations::default();
        let mut functions_by_file: HashMap<_, Vec<_>> = HashMap::new();
        for (index, function) in module.functions.iter().enumerate() {
            declarations
                .0
                .entry((function.span.file.clone(), function.node_id))
                .or_default()
                .push(DeclarationSite {
                    span: function.span.clone(),
                    package: function.package_name.clone(),
                    index,
                });
            functions_by_file
                .entry((&function.span.file, function.package_name.as_deref()))
                .or_default()
                .push(index);
        }
        let mut handlers_by_file: HashMap<_, Vec<_>> = HashMap::new();
        for (index, handler) in module.handlers.iter().enumerate() {
            handlers_by_file
                .entry((&handler.span.file, handler.package_name.as_deref()))
                .or_default()
                .push(index);
        }
        let mut values_by_file: HashMap<_, Vec<_>> = HashMap::new();
        for (index, value) in module.module_values.iter().enumerate() {
            values_by_file
                .entry((&value.span.file, value.package_name.as_deref()))
                .or_default()
                .push(index);
        }
        let types = module
            .types
            .iter()
            .filter_map(|d| source_adt(&environment, d))
            .collect();
        Self {
            module,
            environment,
            declarations: Arc::new(declarations),
            types,
            interner,
            functions_by_file,
            handlers_by_file,
            values_by_file,
        }
    }

    fn source(&mut self, file: Option<OwnedSource<'_>>) -> SourceObservation {
        let bodies = self.source_bodies(file);
        let clauses = self.source_clauses(file);
        let initializers = self.source_initializers(file);
        let external = if file.is_some() {
            self.referenced_external_signatures(&bodies, &clauses)
        } else {
            Vec::new()
        };
        SourceObservation {
            types: self.types.clone(),
            bodies,
            external,
            clauses,
            initializers,
        }
    }

    fn source_bodies(&mut self, file: Option<OwnedSource<'_>>) -> Vec<(usize, Body)> {
        let indexes = match file {
            Some(file) => self
                .functions_by_file
                .get(&file)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            None => &[],
        };
        let interner = &mut self.interner;
        let observe = |index| {
            Self::body(
                self.module,
                &self.environment,
                &self.declarations,
                interner,
                index,
                file,
            )
        };
        match file {
            Some(_) => indexes.iter().copied().map(observe).collect(),
            None => (0..self.module.functions.len()).map(observe).collect(),
        }
    }

    fn source_clauses(&self, file: Option<OwnedSource<'_>>) -> HashMap<NodeId, Clause> {
        let mut clauses = HashMap::new();
        let observe_handler = |index: usize| {
            let handler = &self.module.handlers[index];
            for clause in &handler.operation_clauses {
                let input = Body {
                    declarations: Arc::clone(&self.declarations),
                    observed_source: file
                        .map(|(path, owner)| (path.clone(), owner.map(str::to_owned))),
                    ..Body::default()
                };
                if let Some(observed) =
                    crate::analysis::observe_clause(handler, clause, &self.environment, input)
                {
                    clauses.insert(clause.node_id, observed);
                }
            }
        };
        if let Some(file) = file {
            if let Some(indexes) = self.handlers_by_file.get(&file) {
                indexes.iter().copied().for_each(observe_handler);
            }
        } else {
            (0..self.module.handlers.len()).for_each(observe_handler);
        }
        clauses
    }

    fn source_initializers(
        &mut self,
        file: Option<OwnedSource<'_>>,
    ) -> HashMap<NodeId, Initializer> {
        let mut initializers = HashMap::new();
        let observe_initializer = |index: usize| {
            let value = &self.module.module_values[index];
            let input = Body::default();
            if let Some(observed) = crate::analysis::observe_initializer(
                value,
                index,
                &self.environment,
                &mut self.interner,
                input,
            ) {
                initializers.insert(value.node_id, observed);
            }
        };
        if let Some(file) = file {
            if let Some(indexes) = self.values_by_file.get(&file) {
                indexes.iter().copied().for_each(observe_initializer);
            }
        } else {
            (0..self.module.module_values.len()).for_each(observe_initializer);
        }
        initializers
    }

    fn referenced_external_signatures(
        &self,
        bodies: &[(usize, Body)],
        clauses: &HashMap<NodeId, Clause>,
    ) -> Vec<ExternalSignature> {
        let external_index = |d| match d {
            Declaration::External(index) => Some(index),
            _ => None,
        };
        let selected: BTreeSet<_> = bodies
            .iter()
            .map(|(_, body)| body)
            .chain(clauses.values().map(|clause| &clause.body))
            .flat_map(|body| {
                body.function_references
                    .values()
                    .copied()
                    .chain(body.decisions.values().filter_map(|d| d.declaration))
                    .filter_map(external_index)
            })
            .collect();
        selected
            .into_iter()
            .filter_map(|index| self.external(index))
            .collect()
    }

    fn body(
        module: &SurfaceModule,
        environment: &TypeEnvironment,
        declarations: &Arc<Declarations>,
        interner: &mut crate::analysis::VariantDiagnosticInterner,
        index: usize,
        file: Option<OwnedSource<'_>>,
    ) -> (usize, Body) {
        let function = &module.functions[index];
        let mut body = crate::analysis::observe_body(
            function,
            environment,
            interner,
            Body {
                declarations: Arc::clone(declarations),
                observed_source: file.map(|(path, owner)| (path.clone(), owner.map(str::to_owned))),
                ..Body::default()
            },
        );
        if let Some(signature) = environment.function_for(function) {
            body.parameters = parameters(function, signature);
            body.result = ObservedType::ground(&signature.return_type);
            body.signature_effects = signature.effects.clone();
            body.declared_nominal_row =
                declared_nominal_row(environment, function, &signature.effects);
        }
        (index, body)
    }

    fn external(&self, index: usize) -> Option<ExternalSignature> {
        let function = &self.module.functions[index];
        if function.params.iter().any(|param| param.ty.is_none()) || function.return_type.is_none()
        {
            return None;
        }
        let signature = self.environment.function_for(function)?;
        let result = ObservedType::ground(&signature.return_type)?;
        let parameters = parameters(function, signature);
        parameters
            .iter()
            .all(Option::is_some)
            .then(|| ExternalSignature {
                index,
                parameters,
                result,
                effects: signature.effects.clone(),
                declared_nominal_row: declared_nominal_row(
                    &self.environment,
                    function,
                    &signature.effects,
                ),
            })
    }
}

fn parameters(
    function: &Function,
    signature: &crate::types::FunctionSignature,
) -> Vec<Option<ObservedType>> {
    // Recovery keeps every fixed type but only the last variadic element.
    // Keep each observation at its source position.
    let mut fixed = signature.params.iter();
    let last_rest = function.params.iter().rposition(|p| p.is_variadic);
    function
        .params
        .iter()
        .enumerate()
        .map(|(i, param)| {
            let ty = if !param.is_variadic {
                fixed.next()
            } else if Some(i) == last_rest {
                signature.variadic.as_ref()
            } else {
                None
            };
            ty.and_then(ObservedType::ground)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use veln_ast::{BodyLineKind, ExprKind};

    #[test]
    fn declaration_selection_distinguishes_the_same_span_in_different_packages() {
        let source = veln_source::SourceFile::new("main.veln", "fn sample() -> Int\n  1\nend\n");
        let parsed = veln_syntax::parse(&source);
        let mut module = veln_ast::lower_surface_ast(&parsed.tree);
        let mut dependency = module.functions[0].clone();
        dependency.package_name = Some("demo/dependency".into());
        module.functions.push(dependency);
        let observed = PreparedObservation::new(&module);
        let root = &module.functions[0];
        let dependency = &module.functions[1];
        assert_eq!(root.span, dependency.span);
        assert_eq!(root.node_id, dependency.node_id);
        let body = Body {
            declarations: observed.declarations,
            observed_source: Some((source.path().clone(), None)),
            ..Body::default()
        };
        assert!(
            matches!(body.source_declaration(root.node_id, &root.span, None),
            Some(Declaration::Source(id)) if id == root.node_id)
        );
        assert!(matches!(
            body.source_declaration(
                dependency.node_id,
                &dependency.span,
                Some("demo/dependency")
            ),
            Some(Declaration::External(1))
        ));
        assert!(
            body.source_declaration(dependency.node_id, &dependency.span, Some("demo/other"))
                .is_none()
        );
    }

    #[test]
    fn source_declarations_keep_the_full_local_payload_order() {
        let source = veln_source::SourceFile::new(
            "main.veln",
            "type Chain<T>\n  More(n: Int, value: T, tail: Chain<T>)\n  Empty\nend\ntype Flag\n  On\n  Off\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let (types, bodies) = observe_module(&module);
        assert!(bodies.is_empty());
        let [chain, flag] = &types[..] else {
            panic!("{types:?}")
        };
        assert_eq!(chain.identity, "Chain");
        assert_eq!(chain.parameters, ["T"]);
        assert_eq!(flag.identity, "Flag");
        assert_eq!(flag.variants.len(), 2);
        let [(more, fields), (empty, none)] = &chain.variants[..] else {
            panic!("{chain:?}")
        };
        assert_eq!((more.as_str(), empty.as_str()), ("More", "Empty"));
        assert!(none.is_empty());
        let [
            Payload::Concrete(n),
            Payload::Parameter(0),
            Payload::Recursive,
        ] = &fields[..]
        else {
            panic!("{fields:?}")
        };
        assert_eq!(n.display_name(), "Int");
    }

    #[test]
    fn local_reads_keep_the_declaration_visible_at_registration() {
        let source = veln_source::SourceFile::new(
            "main.veln",
            "fn read(x: Int) -> String\n let y = x\n defer\n  let before = y\n  let unknown = later\n  ()\n end\n let y = \"new\"\n let later = 1\n y\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let observed = observe(&module);
        let function = &module.functions[0];
        let lines = &function.body;
        let BodyLineKind::Let {
            pattern: old,
            expr: parameter,
            ..
        } = &lines[0].kind
        else {
            panic!()
        };
        let BodyLineKind::Defer { body, .. } = &lines[1].kind else {
            panic!()
        };
        let BodyLineKind::Let { expr: captured, .. } = &body[0].kind else {
            panic!()
        };
        let BodyLineKind::Let { expr: missing, .. } = &body[1].kind else {
            panic!()
        };
        let BodyLineKind::Let { pattern: new, .. } = &lines[2].kind else {
            panic!()
        };
        let BodyLineKind::Expr { expr: tail } = &lines[4].kind else {
            panic!()
        };
        for (class, read, expected) in [
            (
                "parameter",
                parameter,
                Some(function.params[0].node_id.display("param")),
            ),
            ("captured", captured, Some(old.node_id.display("pattern"))),
            ("not yet declared", missing, None),
            ("replacement", tail, Some(new.node_id.display("pattern"))),
        ] {
            assert_eq!(
                observed[0].local_references.get(&read.node_id),
                expected.as_ref(),
                "{class}"
            );
        }
    }

    #[test]
    fn prelude_calls_retain_instances_without_module_local_declarations() {
        let source = veln_source::SourceFile::new(
            "main.veln",
            "fn main() -> List<Int>\n list_cons(42, list_nil())\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let bodies = observe(&module);
        let body = &bodies[0];
        assert_eq!(body.decisions.len(), 2);
        assert_eq!(body.instances.len(), 2);
        for decision in body.decisions.values() {
            assert!(decision.admitted, "{decision:?}");
            assert_eq!(
                decision.declaration,
                Some(Declaration::Prelude),
                "{decision:?}"
            );
        }
    }

    #[test]
    fn local_callable_does_not_claim_a_same_named_declaration() {
        let source = veln_source::SourceFile::new(
            "main.veln",
            "fn make() -> String\n \"shadowed\"\nend\nfn run(make: fn() -> Int) -> Int\n make()\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let bodies = observe(&module);
        let BodyLineKind::Expr { expr } = &module.functions[1].body[0].kind else {
            panic!("expected a call through the parameter")
        };
        let ExprKind::Call { callee, .. } = &expr.kind else {
            panic!("expected a call through the parameter")
        };
        assert_eq!(
            bodies[1].local_targets.get(&callee.node_id),
            Some(&module.functions[1].params[0].node_id.display("param"))
        );
        assert!(!bodies[1].local_references.contains_key(&callee.node_id));
        let decision = &bodies[1].decisions[&expr.node_id];
        assert!(decision.admitted);
        assert_eq!(decision.target, "make");
        assert_eq!(decision.declaration, None);
    }

    #[test]
    fn body_observations_separate_argument_evidence_from_committed_instances() {
        let source = veln_source::SourceFile::new(
            "main.veln",
            "fn id<T>(x: T) -> T\n x\nend\nfn consume(x: Int) -> Int\n x\nend\nfn caller() -> Int\n let good = consume(id<Int>(1))\n let wrong = consume(id<String>(\"bad\"))\n let missing = consume(absent)\n good\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let bodies = observe(&module);
        let body = &bodies[2];
        assert!(body.failed);
        assert_eq!(body.instances.len(), 1);
        for (index, (class, admitted, ty)) in [
            ("committed", true, Some(Type::int())),
            ("rolled back", false, Some(Type::string())),
            ("recovery", false, None),
        ]
        .into_iter()
        .enumerate()
        {
            let BodyLineKind::Let { expr, .. } = &module.functions[2].body[index].kind else {
                panic!("{class}")
            };
            let ExprKind::Call { args, .. } = &expr.kind else {
                panic!("{class}")
            };
            let decision = &body.decisions[&expr.node_id];
            assert_eq!(decision.admitted, admitted, "{class}: {decision:?}");
            assert_eq!(
                decision.declaration,
                Some(Declaration::Source(module.functions[1].node_id)),
                "{class}"
            );
            let arg = &args[0];
            let value = &body.expressions[&arg.node_id];
            assert_eq!(
                value.expected.as_ref().map(|t| t.0.as_type()),
                Some(&Type::int()),
                "{class}"
            );
            assert_eq!(
                value.synthesized.as_ref().map(|t| t.0.as_type()),
                ty.as_ref(),
                "{class}"
            );
            if let ExprKind::Call { callee, .. } = &arg.kind {
                assert_eq!(
                    body.decisions[&arg.node_id].declaration,
                    Some(Declaration::Source(module.functions[0].node_id)),
                    "{class}"
                );
                assert_eq!(
                    decision.arguments,
                    [(arg.node_id, Evidence::Accepted)],
                    "{class}"
                );
                assert_eq!(
                    body.instances.contains_key(&callee.node_id),
                    admitted,
                    "{class}"
                );
            } else {
                assert_eq!(
                    decision.arguments,
                    [(arg.node_id, Evidence::Recovery)],
                    "{class}"
                );
            }
        }
    }
}
