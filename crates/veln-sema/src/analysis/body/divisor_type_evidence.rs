use std::{borrow::Cow, sync::Arc};

use super::*;
use crate::operator_rules::ConstantIntegers;

/// The checker's recovery type and the independently established shape can
/// differ. Keep this second view local to bodies that can report a zero
/// divisor; it does not participate in inference or call admission.
#[derive(Default)]
pub(super) struct DivisorTypeEvidence {
    expressions: HashMap<NodeId, Evidence>,
    bindings: HashMap<usize, Evidence>,
}

#[derive(Clone, Default)]
enum Evidence {
    #[default]
    Missing,
    Conflict,
    Typed(Type),
    Record(Arc<RecordEvidence>),
}

struct RecordEvidence {
    fields: BTreeMap<String, Evidence>,
    // Projection can survive differences in record shape. Whole-record
    // equality still requires one established label set.
    consistent_labels: bool,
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
            Self::Missing => Self::Missing,
        }
    }

    fn ty(&self) -> Option<&Type> {
        match self {
            Self::Typed(ty) => Some(ty),
            _ => None,
        }
    }

    fn equality_operand_type(&self) -> Option<Cow<'_, Type>> {
        match self {
            Self::Record(record) if record.consistent_labels => {
                let fields = record
                    .fields
                    .iter()
                    .map(|(name, evidence)| {
                        Some((name.clone(), evidence.equality_operand_type()?.into_owned()))
                    })
                    .collect::<Option<_>>()?;
                Some(Cow::Owned(Type::Record(fields)))
            }
            _ => self.ty().map(Cow::Borrowed),
        }
    }

    fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Missing, known) | (known, Self::Missing) => known,
            (Self::Typed(left), Self::Typed(right)) if left == right => Self::Typed(left),
            (Self::Record(left), Self::Record(right)) => Self::Record(left.join(right)),
            (Self::Typed(Type::Record(left)), Self::Typed(Type::Record(right))) => {
                Self::from_record_type(&left).join(Self::from_record_type(&right))
            }
            (Self::Record(fields), Self::Typed(Type::Record(typed)))
            | (Self::Typed(Type::Record(typed)), Self::Record(fields)) => {
                Self::Record(fields).join(Self::from_record_type(&typed))
            }
            _ => Self::Conflict,
        }
    }
}

impl RecordEvidence {
    fn join(self: Arc<Self>, other: Arc<Self>) -> Arc<Self> {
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
                (name.clone(), lhs.join(rhs))
            })
            .collect();
        Arc::new(Self {
            fields,
            consistent_labels,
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
            evidence.bind_pattern(evidence.get(value), pattern, &admitted_position);
        }
    }

    pub(super) fn observe_divisor_evidence(
        &mut self,
        expr: &Expr,
        ty: &Type,
        before: (usize, usize),
    ) {
        let Some(facts) = self.divisor_type_evidence.as_mut() else {
            return;
        };
        let local = match &expr.kind {
            ExprKind::NamePath { segments, .. } if let [name] = segments.as_slice() => self
                .binding_positions
                .get(name)
                .and_then(|indices| indices.last())
                .copied(),
            _ => None,
        };
        facts.observe(
            expr,
            ty,
            local,
            before != (self.diagnostics.len(), self.rejected_call_applications),
            &self.environment.adts,
        );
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
    ) {
        match &pattern.kind {
            PatternKind::Binding(name) => {
                if let Some(index) = admitted_position(name, &pattern.span) {
                    self.bindings.insert(index, value);
                }
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    self.bind_pattern(value.field(&field.name), &field.pattern, admitted_position);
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
        adts: &crate::adt::registry::AdtRegistry,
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
                .unwrap_or_else(inferred),
            ExprKind::Record(fields) if matches!(ty, Type::Record(_)) => self.record_result(fields),
            ExprKind::List(items) if !items.is_empty() => self.vector_result(items, adts),
            ExprKind::Dict(entries) if !entries.is_empty() => self.dictionary_result(entries, adts),
            ExprKind::FieldAccess { base, field, .. } => self
                .expressions
                .get(&base.node_id)
                .map_or_else(inferred, |value| value.field(field)),
            ExprKind::Begin { .. }
            | ExprKind::BranchBody { .. }
            | ExprKind::If {
                else_branch: Some(_),
                ..
            }
            | ExprKind::Match { .. } => self.control_flow_result(expr),
            ExprKind::Prefix { expr, .. } if self.get(expr).ty() == Some(ty) => {
                Evidence::from_type(ty)
            }
            ExprKind::Prefix { .. } => Evidence::Missing,
            ExprKind::Binary {
                op: BinaryOp::PipeGreater,
                ..
            } => inferred(),
            ExprKind::Binary { op, left, right } => {
                self.operator_result(*op, left, right, ty, adts)
            }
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

    fn vector_result(&self, items: &[Expr], adts: &crate::adt::registry::AdtRegistry) -> Evidence {
        self.collection_member_type(items.iter(), adts)
            .map_or(Evidence::Missing, |item| Evidence::Typed(Type::vec(item)))
    }

    fn dictionary_result(
        &self,
        entries: &[veln_ast::DictEntry],
        adts: &crate::adt::registry::AdtRegistry,
    ) -> Evidence {
        let keys = self.collection_member_type(entries.iter().map(|entry| &entry.key), adts);
        let values = self.collection_member_type(entries.iter().map(|entry| &entry.value), adts);
        keys.zip(values).map_or(Evidence::Missing, |(key, value)| {
            Evidence::Typed(Type::dict(key, value))
        })
    }

    fn collection_member_type<'a>(
        &self,
        members: impl IntoIterator<Item = &'a Expr>,
        adts: &crate::adt::registry::AdtRegistry,
    ) -> Option<Type> {
        // The checker's ordinary collection inference discards refused members.
        // For type evidence, use every member whose type is established even
        // when its evaluation is refused. Unlike a branch, a collection needs
        // a compatible type for *each* member.
        let mut types = members.into_iter().map(|member| {
            let ty = self
                .expressions
                .get(&member.node_id)?
                .equality_operand_type()?;
            crate::semantic_model::type_is_ground(&ty).then_some(ty)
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
        match joined {
            Some(joined) => joined.resolved_result_type(),
            None => Some(first.into_owned()),
        }
    }

    fn control_flow_result(&self, expr: &Expr) -> Evidence {
        match &expr.kind {
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => match body.last() {
                Some(BodyLine {
                    kind: BodyLineKind::Expr { expr },
                    ..
                }) => self.get(expr),
                _ => Evidence::from_type(&Type::unit()),
            },
            ExprKind::If {
                then_branch,
                else_if_branches,
                else_branch: Some(alternative),
                ..
            } => std::iter::once(then_branch.as_ref())
                .chain(else_if_branches.iter().map(|branch| &branch.expr))
                .chain(std::iter::once(alternative.as_ref()))
                .map(|branch| self.get(branch))
                .fold(Evidence::Missing, Evidence::join),
            ExprKind::Match { arms, .. } => arms
                .iter()
                .map(|arm| self.get(&arm.expr))
                .fold(Evidence::Missing, Evidence::join),
            _ => unreachable!("expected a block or branches with a result"),
        }
    }

    fn operator_result(
        &self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        result: &Type,
        adts: &crate::adt::registry::AdtRegistry,
    ) -> Evidence {
        let left = self.get(left);
        let right = self.get(right);
        if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
            let (Some(lhs), Some(rhs)) =
                (left.equality_operand_type(), right.equality_operand_type())
            else {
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
        let satisfied = match op {
            BinaryOp::And | BinaryOp::Or => *lhs == Type::bool() && lhs == rhs,
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => {
                (*lhs == Type::int() || *lhs == Type::float()) && lhs == rhs
            }
            _ => lhs == result && rhs == result,
        };
        if satisfied {
            Evidence::from_type(result)
        } else {
            Evidence::Missing
        }
    }
}
