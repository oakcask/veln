use std::{borrow::Cow, sync::Arc};

use super::*;
use crate::adt::{
    descriptors::{AdtConstructor, AdtVariantKind},
    registry::{AdtRegistry, VariantLookup},
};
use crate::operator_rules::ConstantIntegers;

mod control_flow;

/// The checker's recovery type and the independently established shape can
/// differ. Keep this second view local to bodies that can report a zero
/// divisor; it does not participate in inference or call admission.
#[derive(Default)]
pub(super) struct DivisorTypeEvidence {
    expressions: HashMap<NodeId, Evidence>,
    bindings: HashMap<usize, Evidence>,
    constructor_results: HashMap<NodeId, Evidence>,
    constructor_patterns: HashMap<NodeId, ConstructorSelection>,
}

#[derive(Clone, Default)]
enum Evidence {
    #[default]
    Missing,
    Conflict,
    Typed(Type),
    EmptyVector,
    Record(Arc<RecordEvidence>),
    Constructor(Arc<ConstructorEvidence>),
}

struct RecordEvidence {
    fields: BTreeMap<String, Evidence>,
    // Projection can survive differences in record shape. Whole-record
    // equality still requires one established label set.
    consistent_labels: bool,
}

struct ConstructorSelection {
    identity: String,
    variant: String,
}

impl From<AdtConstructor<'_>> for ConstructorSelection {
    fn from(constructor: AdtConstructor<'_>) -> Self {
        Self {
            identity: constructor.descriptor.identity(),
            variant: constructor.variant.name.clone(),
        }
    }
}

struct ConstructorEvidence {
    identity: String,
    variants: BTreeMap<String, Vec<Evidence>>,
    // A checked whole type may be used by equality, but never to fill a
    // missing or conflicting payload of a constructed value.
    whole_type: Option<Type>,
}

impl Evidence {
    fn from_type(ty: &Type) -> Self {
        if *ty == Type::Unknown {
            Self::Missing
        } else {
            Self::Typed(ty.clone())
        }
    }

    fn from_record_type(fields: &[(String, Type)]) -> Self {
        Self::record(
            fields
                .iter()
                .map(|(name, ty)| (name.clone(), Self::from_type(ty))),
        )
    }

    fn record(fields: impl ExactSizeIterator<Item = (String, Self)>) -> Self {
        let count = fields.len();
        let fields: BTreeMap<_, _> = fields.collect();
        Self::Record(Arc::new(RecordEvidence {
            consistent_labels: fields.len() == count,
            fields,
        }))
    }

    fn field(&self, name: &str) -> Self {
        match self {
            Self::Typed(ty) => ty.record_field(name).map_or(Self::Missing, Self::from_type),
            Self::Record(record) => record.fields.get(name).cloned().unwrap_or_default(),
            Self::Conflict => Self::Conflict,
            Self::Constructor(_) | Self::EmptyVector | Self::Missing => Self::Missing,
        }
    }

    fn payload(&self, selected: &ConstructorSelection, index: usize, adts: &AdtRegistry) -> Self {
        match self {
            Self::Constructor(constructed) if constructed.identity == selected.identity => {
                constructed
                    .variants
                    .get(&selected.variant)
                    .and_then(|fields| fields.get(index))
                    .cloned()
                    .unwrap_or_default()
            }
            Self::Typed(ty) => {
                let Some(descriptor) = adts
                    .descriptor_for_type(ty)
                    .filter(|descriptor| descriptor.identity() == selected.identity)
                    .filter(|_| admits_variant(ty, &selected.variant))
                else {
                    return Self::Missing;
                };
                let VariantLookup::Found(variant) =
                    adts.variant_for_descriptor(descriptor, &selected.variant)
                else {
                    return Self::Missing;
                };
                adt::payload_type(
                    ty,
                    AdtConstructor {
                        descriptor,
                        variant,
                    },
                    index,
                )
                .map_or(Self::Missing, |ty| Self::from_type(&ty))
            }
            Self::Conflict => Self::Conflict,
            _ => Self::Missing,
        }
    }

    fn ty(&self) -> Option<&Type> {
        match self {
            Self::Typed(ty) => Some(ty),
            _ => None,
        }
    }

    fn established_type(&self) -> Option<Cow<'_, Type>> {
        match self {
            Self::Record(record) if record.consistent_labels => {
                let fields = record
                    .fields
                    .iter()
                    .map(|(name, evidence)| {
                        Some((name.clone(), evidence.established_type()?.into_owned()))
                    })
                    .collect::<Option<_>>()?;
                Some(Cow::Owned(Type::Record(fields)))
            }
            Self::Constructor(value) => value.whole_type.as_ref().map(Cow::Borrowed),
            _ => self.ty().map(Cow::Borrowed),
        }
    }

    fn join(self, other: Self, adts: &AdtRegistry) -> Self {
        match (self, other) {
            (Self::Missing, known) | (known, Self::Missing) => known,
            (Self::Typed(left), Self::Typed(right)) if left == right => Self::Typed(left),
            (Self::EmptyVector, Self::EmptyVector) => Self::EmptyVector,
            (Self::EmptyVector, Self::Typed(ty)) | (Self::Typed(ty), Self::EmptyVector)
                if ty.vec_part().is_some() && crate::semantic_model::type_is_ground(&ty) =>
            {
                // Only a syntactic empty vector supplies this incomplete
                // contribution. A missing or recovered member cannot do so.
                Self::Typed(ty)
            }
            (Self::Record(left), Self::Record(right)) => Self::Record(left.join(right, adts)),
            (Self::Typed(Type::Record(left)), Self::Typed(Type::Record(right))) => {
                Self::from_record_type(&left).join(Self::from_record_type(&right), adts)
            }
            (Self::Record(fields), Self::Typed(Type::Record(typed)))
            | (Self::Typed(Type::Record(typed)), Self::Record(fields)) => {
                Self::Record(fields).join(Self::from_record_type(&typed), adts)
            }
            (Self::Constructor(left), Self::Constructor(right))
                if left.identity == right.identity =>
            {
                Self::Constructor(left.join(right, adts))
            }
            (Self::Constructor(value), Self::Typed(ty))
            | (Self::Typed(ty), Self::Constructor(value)) => {
                ConstructorEvidence::from_type(ty, &value.identity, adts)
                    .map_or(Self::Conflict, |other| {
                        Self::Constructor(value.join(Arc::new(other), adts))
                    })
            }
            (Self::Typed(left), Self::Typed(right)) => {
                join_established_adts(&left, &right, adts).map_or(Self::Conflict, Self::Typed)
            }
            _ => Self::Conflict,
        }
    }
}

// Reuse the ordinary nominal contribution join, but never seed it with an
// expected or recovered type. Structural evidence is joined field by field.
fn join_established_adts(left: &Type, right: &Type, adts: &AdtRegistry) -> Option<Type> {
    if left == right {
        return Some(left.clone());
    }
    if !matches!(left, Type::Named { .. } | Type::VariantRefinement { .. }) {
        return None;
    }
    let left_ground = crate::semantic_model::type_is_ground(left);
    let right_ground = crate::semantic_model::type_is_ground(right);
    if !(left_ground && right_ground
        || left_ground && unconstrained_none(right)
        || right_ground && unconstrained_none(left))
    {
        return None;
    }
    let mut join = AggregateTypeJoin::new_resolved_refinement(adts, left)?;
    if !join.try_join_resolved(adts, right) {
        return None;
    }
    join.resolved_result_type()
}

// The ordinary join can complete an empty Option alternative from a sibling.
// An incomplete payload-bearing type must not get the same privilege.
fn unconstrained_none(ty: &Type) -> bool {
    matches!(ty, Type::VariantRefinement { identity, args, variants, .. }
        if identity == Type::COMPILER_OPTION_IDENTITY
            && args.as_slice() == [Type::Unknown]
            && variants.as_ref() == ["None"])
}

impl RecordEvidence {
    fn join(self: Arc<Self>, other: Arc<Self>, adts: &AdtRegistry) -> Arc<Self> {
        if Arc::ptr_eq(&self, &other) {
            return self;
        }
        let consistent_labels = self.consistent_labels
            && other.consistent_labels
            && self.fields.keys().eq(other.fields.keys());
        let (left, right) = (&self.fields, &other.fields);
        let fields = left
            .keys()
            .chain(right.keys().filter(|name| !left.contains_key(*name)))
            .map(|name| {
                let lhs = left.get(name).cloned().unwrap_or_default();
                let rhs = right.get(name).cloned().unwrap_or_default();
                (name.clone(), lhs.join(rhs, adts))
            })
            .collect();
        Arc::new(Self {
            fields,
            consistent_labels,
        })
    }
}

fn admits_variant(ty: &Type, variant: &str) -> bool {
    match ty {
        Type::VariantRefinement { variants, .. } => variants.iter().any(|case| case == variant),
        _ => true,
    }
}

impl ConstructorEvidence {
    fn from_type(ty: Type, identity: &str, adts: &AdtRegistry) -> Option<Self> {
        let descriptor = adts.descriptor_for_type(&ty)?;
        if descriptor.identity() != identity {
            return None;
        }
        let variants = descriptor
            .variants
            .iter()
            .filter(|variant| admits_variant(&ty, &variant.name))
            .map(|variant| {
                let payloads = (0..variant.payload_fields.len())
                    .map(|index| {
                        adt::payload_type(
                            &ty,
                            AdtConstructor {
                                descriptor,
                                variant,
                            },
                            index,
                        )
                        .map_or(Evidence::Missing, |ty| Evidence::from_type(&ty))
                    })
                    .collect();
                (variant.name.clone(), payloads)
            })
            .collect();
        Some(Self {
            identity: identity.to_owned(),
            variants,
            whole_type: Some(ty),
        })
    }

    fn join(self: Arc<Self>, other: Arc<Self>, adts: &AdtRegistry) -> Arc<Self> {
        if Arc::ptr_eq(&self, &other) {
            return self;
        }
        let mut variants = self.variants.clone();
        for (variant, right) in &other.variants {
            variants
                .entry(variant.clone())
                .and_modify(|left| {
                    debug_assert_eq!(left.len(), right.len(), "resolved variant changed arity");
                    for (lhs, rhs) in left.iter_mut().zip(right) {
                        *lhs = std::mem::take(lhs).join(rhs.clone(), adts);
                    }
                })
                .or_insert_with(|| right.clone());
        }
        Arc::new(Self {
            identity: self.identity.clone(),
            variants,
            whole_type: self
                .whole_type
                .as_ref()
                .zip(other.whole_type.as_ref())
                .and_then(|(left, right)| join_established_adts(left, right, adts)),
        })
    }
}

impl FunctionChecker<'_> {
    pub(in crate::analysis) fn infer_handler_clause_expr(
        &mut self,
        expr: &Expr,
        expected: &ExpectedType,
    ) -> Type {
        self.divisor_type_evidence =
            DivisorTypeEvidence::for_roots(vec![expr], &mut self.constant_integers);
        self.infer_expr(expr, Some(expected))
    }

    pub(super) fn bind_divisor_evidence(&mut self, value: &Expr, pattern: &Pattern, start: usize) {
        if start < self.bindings.len()
            && let Some(evidence) = &mut self.divisor_type_evidence
        {
            let admitted_position = |name: &str, span: &SourceSpan| {
                let &index = self.binding_positions.get(name)?.last()?;
                // A rejected duplicate must not change the first binding's evidence.
                let (_, declared_span) = self.local_names.get(name)?;
                (index >= start && declared_span == span).then_some(index)
            };
            evidence.bind_pattern(
                evidence.get(value),
                pattern,
                &admitted_position,
                &self.environment.adts,
            );
        }
    }

    pub(super) fn observe_divisor_constructor_pattern(
        &mut self,
        pattern: &Pattern,
        selected: Option<AdtConstructor<'_>>,
    ) {
        if let Some(facts) = &mut self.divisor_type_evidence {
            if let Some(constructor) = selected {
                facts
                    .constructor_patterns
                    .insert(pattern.node_id, constructor.into());
            } else {
                facts.constructor_patterns.remove(&pattern.node_id);
            }
        }
    }

    pub(super) fn observe_incomplete_divisor_constructor(
        &mut self,
        expr: &Expr,
        selected: AdtConstructor<'_>,
        ty: &Type,
    ) {
        if let Some(facts) = &mut self.divisor_type_evidence
            && unconstrained_none(ty)
            && !self
                .environment
                .adts
                .descriptor_is_quarantined(selected.descriptor)
        {
            // A selected None can acquire its parameter from an admitted
            // sibling even if it needs a type when checked on its own.
            facts
                .constructor_results
                .insert(expr.node_id, Evidence::from_type(ty));
        }
    }

    pub(super) fn observe_divisor_constructor_result(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        selected: AdtConstructor<'_>,
        ty: Option<&Type>,
    ) {
        if let Some(facts) = &mut self.divisor_type_evidence {
            let whole_type = ty.cloned().or_else(|| {
                // Some's single payload determines its entire nominal type.
                // This is not a successful constructor application: a refused
                // payload contributes no inference constraints.
                let [arg] = args else { return None };
                if selected.variant.kind != AdtVariantKind::OptionSome {
                    return None;
                }
                let evidence = facts.get(arg);
                let payload = evidence.established_type()?;
                crate::semantic_model::type_is_ground(&payload).then(|| {
                    adt::refined_constructed_type_from_args(selected, &[payload.into_owned()])
                })
            });
            let ConstructorSelection { identity, variant } = selected.into();
            let payloads = args.iter().map(|arg| facts.get(arg)).collect();
            facts.constructor_results.insert(
                expr.node_id,
                Evidence::Constructor(Arc::new(ConstructorEvidence {
                    identity,
                    variants: BTreeMap::from([(variant, payloads)]),
                    whole_type,
                })),
            );
        }
    }

    pub(super) fn observe_divisor_handle_result(
        &mut self,
        expr: &Expr,
        body: &Expr,
        entries_admitted: bool,
    ) {
        if let Some(facts) = &mut self.divisor_type_evidence {
            let evidence = if entries_admitted {
                facts.get(body)
            } else {
                Evidence::Missing
            };
            facts.expressions.insert(expr.node_id, evidence);
        }
    }

    pub(super) fn observe_divisor_evidence(
        &mut self,
        expr: &Expr,
        ty: &Type,
        before: (usize, usize),
    ) {
        let Some(facts) = self.divisor_type_evidence.as_ref() else {
            return;
        };
        let refused = before != (self.diagnostics.len(), self.rejected_call_applications);
        let propagation = if refused && let ExprKind::Try { expr: inner, .. } = &expr.kind {
            // A refused operand can still establish a Result type (for
            // example, a block with a separately typed tail). The recovery
            // type of `?` is not evidence: require a valid projection and
            // check the enclosing error type independently of that recovery.
            Some(if self.defer_blocks.is_empty() {
                facts.try_result(
                    inner,
                    self.try_enclosing_result_error().as_ref(),
                    &self.environment.adts,
                )
            } else {
                Evidence::Missing
            })
        } else {
            None
        };
        let facts = self.divisor_type_evidence.as_mut().unwrap();
        if let Some(evidence) = propagation {
            facts.expressions.insert(expr.node_id, evidence);
            return;
        }
        let local = match &expr.kind {
            ExprKind::NamePath { segments, .. } if let [name] = segments.as_slice() => self
                .binding_positions
                .get(name)
                .and_then(|indices| indices.last())
                .copied(),
            _ => None,
        };
        facts.observe(expr, ty, local, refused, &self.environment.adts);
    }
}

impl DivisorTypeEvidence {
    pub(super) fn for_body(body: &[BodyLine]) -> (ConstantIntegers, Option<Box<Self>>) {
        let mut constants = ConstantIntegers::default();
        let mut pending = Vec::new();
        let mut lines: Vec<_> = body.iter().collect();
        while let Some(line) = lines.pop() {
            match &line.kind {
                BodyLineKind::Let { expr, .. } | BodyLineKind::Expr { expr } => pending.push(expr),
                BodyLineKind::Defer { body, .. } => lines.extend(body),
            }
        }
        let evidence = Self::for_roots(pending, &mut constants);
        (constants, evidence)
    }

    fn for_roots(mut pending: Vec<&Expr>, constants: &mut ConstantIntegers) -> Option<Box<Self>> {
        while let Some(expr) = pending.pop() {
            if let ExprKind::Binary { op, right, .. } = &expr.kind
                && constants.is_zero_divisor(*op, right)
            {
                return Some(Box::default());
            }
            expr.for_each_child(&mut |child| pending.push(child));
        }
        None
    }

    fn get(&self, expr: &Expr) -> Evidence {
        self.expressions
            .get(&expr.node_id)
            .cloned()
            .unwrap_or_default()
    }

    fn try_result(
        &self,
        inner: &Expr,
        enclosing_error: Option<&Type>,
        adts: &AdtRegistry,
    ) -> Evidence {
        let result = match self.expressions.get(&inner.node_id) {
            Some(Evidence::Typed(ty)) => Some(ty),
            Some(Evidence::Constructor(value)) => value.whole_type.as_ref(),
            _ => None,
        };
        let Some((success, error)) = result.and_then(adt::propagation_result_parts) else {
            return Evidence::Missing;
        };
        if enclosing_error.is_some_and(|expected| {
            !crate::semantic_model::type_is_ground(error)
                || !is_assignable_with_registry(expected, error, adts)
        }) {
            return Evidence::Missing;
        }
        Evidence::from_type(success)
    }

    pub(super) fn has_int(&self, expr: &Expr) -> bool {
        self.expressions.get(&expr.node_id).and_then(Evidence::ty) == Some(&Type::int())
    }

    pub(super) fn truncate_bindings(&mut self, range: std::ops::Range<usize>) {
        for index in range {
            self.bindings.remove(&index);
        }
    }

    fn bind_pattern(
        &mut self,
        value: Evidence,
        pattern: &Pattern,
        admitted_position: &impl Fn(&str, &SourceSpan) -> Option<usize>,
        adts: &AdtRegistry,
    ) {
        match &pattern.kind {
            PatternKind::Binding(name) => {
                if let Some(index) = admitted_position(name, &pattern.span) {
                    self.bindings.insert(index, value);
                }
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    self.bind_pattern(
                        value.field(&field.name),
                        &field.pattern,
                        admitted_position,
                        adts,
                    );
                }
            }
            PatternKind::Constructor { args, .. } => {
                for (index, arg) in args.iter().enumerate() {
                    let payload = self
                        .constructor_patterns
                        .get(&pattern.node_id)
                        .map_or(Evidence::Missing, |selected| {
                            value.payload(selected, index, adts)
                        });
                    self.bind_pattern(payload, arg, admitted_position, adts);
                }
            }
            _ => {}
        }
    }

    pub(super) fn observe(
        &mut self,
        expr: &Expr,
        ty: &Type,
        local: Option<usize>,
        refused: bool,
        adts: &AdtRegistry,
    ) {
        let inferred = || {
            if refused {
                Evidence::Missing
            } else {
                Evidence::from_type(ty)
            }
        };
        let evidence = match &expr.kind {
            ExprKind::NamePath { .. } => local
                .and_then(|index| self.bindings.get(&index))
                .cloned()
                .or_else(|| self.constructor_results.remove(&expr.node_id))
                .unwrap_or_else(inferred),
            // Handler setup is checked separately from the body in infer_handle.
            ExprKind::Handle { .. } => return,
            ExprKind::Record(fields) if matches!(ty, Type::Record(_)) => self.record_result(fields),
            ExprKind::List(items) if !items.is_empty() => self.vector_result(items, adts),
            ExprKind::List(_) if !refused && ty.vec_part() == Some(&Type::Unknown) => {
                Evidence::EmptyVector
            }
            ExprKind::Dict(entries) if !entries.is_empty() => self.dictionary_result(entries, adts),
            ExprKind::FieldAccess { base, field, .. } => self
                .expressions
                .get(&base.node_id)
                .map_or_else(inferred, |value| value.field(field)),
            ExprKind::Begin { .. }
            | ExprKind::BranchBody { .. }
            | ExprKind::If { .. }
            | ExprKind::Match { .. } => self.control_flow_result(expr, adts),
            ExprKind::Prefix { expr, .. } if self.get(expr).ty() == Some(ty) => {
                Evidence::from_type(ty)
            }
            ExprKind::Prefix { .. } => Evidence::Missing,
            ExprKind::Binary {
                op: BinaryOp::PipeGreater,
                right,
                ..
            } => self
                .constructor_results
                .remove(&right.node_id)
                .unwrap_or_else(inferred),
            ExprKind::Call { .. } => self
                .constructor_results
                .remove(&expr.node_id)
                .unwrap_or_else(inferred),
            ExprKind::Binary { op, left, right } => self.operator_result(*op, left, right, adts),
            _ => inferred(),
        };
        self.expressions.insert(expr.node_id, evidence);
    }

    fn record_result(&self, fields: &[veln_ast::RecordField]) -> Evidence {
        Evidence::record(
            fields
                .iter()
                .map(|field| (field.name.clone(), self.get(&field.expr))),
        )
    }

    fn vector_result(&self, items: &[Expr], adts: &AdtRegistry) -> Evidence {
        self.collection_member_type(items.iter(), adts)
            .map_or(Evidence::Missing, |item| Evidence::Typed(Type::vec(item)))
    }

    fn dictionary_result(&self, entries: &[veln_ast::DictEntry], adts: &AdtRegistry) -> Evidence {
        let keys = self.collection_member_type(entries.iter().map(|entry| &entry.key), adts);
        let values = self.collection_member_type(entries.iter().map(|entry| &entry.value), adts);
        keys.zip(values).map_or(Evidence::Missing, |(key, value)| {
            Evidence::Typed(Type::dict(key, value))
        })
    }

    fn collection_member_type<'a>(
        &self,
        members: impl IntoIterator<Item = &'a Expr>,
        adts: &AdtRegistry,
    ) -> Option<Type> {
        // The checker's ordinary collection inference discards refused members.
        // For type evidence, use every member whose type is established even
        // when its evaluation is refused. Unlike a branch, a collection needs
        // a compatible type for *each* member.
        let mut types = members.into_iter().map(|member| {
            let ty = self.expressions.get(&member.node_id)?.established_type()?;
            (crate::semantic_model::type_is_ground(&ty) || unconstrained_none(&ty)).then_some(ty)
        });
        let first = types.next()??;
        let mut joined = None::<AggregateTypeJoin>;
        for ty in types {
            let ty = ty?;
            if joined.is_none() && ty == first {
                continue;
            }
            let join = match &mut joined {
                Some(join) => join,
                slot => slot.insert(AggregateTypeJoin::new(adts, &first)?),
            };
            if !join.try_join(adts, &ty) {
                return None;
            }
        }
        let result = match joined {
            Some(joined) => joined.resolved_result_type()?,
            None => first.into_owned(),
        };
        crate::semantic_model::type_is_ground(&result).then_some(result)
    }

    fn operator_result(
        &self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        adts: &AdtRegistry,
    ) -> Evidence {
        let left = self.get(left);
        let right = self.get(right);
        if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
            let (Some(lhs), Some(rhs)) = (left.established_type(), right.established_type()) else {
                return Evidence::Missing;
            };
            return if crate::semantic_model::types_are_ground([lhs.as_ref(), rhs.as_ref()])
                && crate::type_relations::equality_operands_compatible(&lhs, &rhs, adts)
            {
                Evidence::from_type(&Type::bool())
            } else {
                Evidence::Missing
            };
        }
        let (Some(lhs), Some(rhs)) = (left.ty(), right.ty()) else {
            // Neither a missing input nor an input conflict is a result conflict.
            return Evidence::Missing;
        };
        if lhs != rhs {
            return Evidence::Missing;
        }
        let result = match op {
            BinaryOp::And | BinaryOp::Or if *lhs == Type::bool() => Type::bool(),
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual
                if *lhs == Type::int() || *lhs == Type::float() =>
            {
                Type::bool()
            }
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide
                if *lhs == Type::int() || *lhs == Type::float() =>
            {
                lhs.clone()
            }
            BinaryOp::Remainder
            | BinaryOp::BitwiseOr
            | BinaryOp::BitwiseXor
            | BinaryOp::BitwiseAnd
            | BinaryOp::ShiftLeft
            | BinaryOp::ShiftRight
            | BinaryOp::ShiftRightLogical
                if *lhs == Type::int() =>
            {
                Type::int()
            }
            _ => return Evidence::Missing,
        };
        Evidence::Typed(result)
    }
}
