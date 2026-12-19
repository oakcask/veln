use std::collections::{BTreeMap, HashMap};

use super::evidence_fields::{EvidenceFields, FieldEvidence, FieldNode, count_update};

type WitnessFields = EvidenceFields<IntBranchEvidence>;
pub(super) type WitnessKey = (bool, bool, Option<*const FieldNode<IntBranchEvidence>>);

use super::evidence_paths::{
    has_int_evidence_paths, nominal_arguments, nominal_owner, visit_selectable_children,
};
use super::{OperandEvidence, ResultRecovery, Type};

/// At a selectable path an arm can independently establish Int, oppose it
/// with a known non-integer type, or provide no type. A union retains both
/// witnesses when the branches disagree.
#[derive(Clone, Default)]
pub(in crate::analysis::body) struct IntBranchEvidence {
    // At a result path this witnesses Int. A nominal owner key uses
    // the same bit to witness the declaration's identity.
    pub(super) established: bool,
    pub(super) non_int: bool,
    fields: WitnessFields,
}

impl FieldEvidence for IntBranchEvidence {}

impl IntBranchEvidence {
    pub(super) fn new(established: bool, fields: BTreeMap<String, Self>) -> Self {
        Self {
            established,
            fields: WitnessFields::new(fields),
            ..Self::default()
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.established && !self.non_int && self.fields.root().is_none()
    }

    pub(super) fn field(&self, name: &str) -> Self {
        self.fields.get(name).cloned().unwrap_or_default()
    }

    pub(super) fn key(&self) -> WitnessKey {
        (self.established, self.non_int, self.fields.root())
    }

    pub(super) fn has_int_conflict(&self) -> bool {
        self.established && self.non_int
    }

    pub(super) fn union(&mut self, other: &Self) {
        self.established |= other.established;
        self.non_int |= other.non_int;
        self.fields = Self::union_fields(&self.fields, &other.fields, &mut HashMap::new());
    }

    fn union_fields(
        left: &WitnessFields,
        right: &WitnessFields,
        joined: &mut HashMap<WitnessPair, WitnessFields>,
    ) -> WitnessFields {
        count_update();
        let Some(a) = left.root() else {
            return right.clone();
        };
        let Some(b) = right.root() else {
            return left.clone();
        };
        if a == b {
            return left.clone();
        }
        let key = (a, b);
        if let Some(fields) = joined.get(&key) {
            return fields.clone();
        }
        let fields = left.union(right, &mut |lhs, rhs| {
            let established = lhs.established || rhs.established;
            let non_int = lhs.non_int || rhs.non_int;
            let fields = Self::union_fields(&lhs.fields, &rhs.fields, joined);
            (established != lhs.established
                || non_int != lhs.non_int
                || fields.root() != lhs.fields.root())
            .then_some(Self {
                established,
                non_int,
                fields,
            })
        });
        joined.insert(key, fields.clone());
        fields
    }

    pub(super) fn observe(&mut self, actual: &Type, missing: &ResultRecovery) {
        if *actual == Type::int() && !missing.is_whole() {
            self.established = true;
        } else {
            let observed = Self::observe_type(actual, missing, &mut HashMap::new());
            self.union(&observed);
        }
    }

    fn observe_type<'a>(
        actual: &'a Type,
        missing: &ResultRecovery,
        clean: &mut HashMap<(&'a str, *const Type), Self>,
    ) -> Self {
        if missing.is_whole() {
            return Self::default();
        }
        if *actual == Type::int() {
            return Self::new(true, BTreeMap::new());
        }
        // Named type arguments share storage. Reuse a clean subtree even
        // when it occurs at more than one argument path in this value.
        let key = nominal_arguments(actual)
            .filter(|(_, args)| !args.is_empty() && !missing.has_recovery())
            .map(|(identity, args)| (identity, args.as_ptr()));
        if let Some(observed) = key.and_then(|key| clean.get(&key)) {
            return observed.clone();
        }
        let fields = Self::observe_fields(actual, missing, clean);
        let result = Self::with_owner(actual, fields);
        if let Some(key) = key {
            clean.insert(key, result.clone());
        }
        result
    }

    fn observe_fields<'a>(
        actual: &'a Type,
        missing: &ResultRecovery,
        clean: &mut HashMap<(&'a str, *const Type), Self>,
    ) -> BTreeMap<String, Self> {
        let mut fields = BTreeMap::new();
        let mut seen = std::collections::HashSet::new();
        visit_selectable_children(actual, |name, ty| {
            if (!matches!(actual, Type::Record(_)) || seen.insert(name.to_string()))
                && has_int_evidence_paths(ty)
            {
                let field = Self::observe_type(ty, &missing.field(name), clean);
                if !field.is_empty() {
                    fields.insert(name.to_string(), field);
                }
            }
        });
        fields
    }

    fn with_owner(ty: &Type, mut fields: BTreeMap<String, Self>) -> Self {
        let established = *ty == Type::int();
        if !established && let Some((identity, _)) = nominal_arguments(ty) {
            fields
                .entry(nominal_owner(identity))
                .or_default()
                .established = true;
        }
        Self {
            non_int: !established
                && matches!(
                    ty,
                    Type::Named { .. }
                        | Type::VariantRefinement { .. }
                        | Type::Record(_)
                        | Type::Function { .. }
                ),
            ..Self::new(established, fields)
        }
    }

    /// Project each independently witnessed payload path onto the parameter
    /// it constrains. The template is finite, even for recursive ADTs.
    pub(super) fn contribute_template(&self, template: &Type, arguments: &mut [Self]) {
        if self.is_empty() {
            return;
        }
        if let Type::InferenceSlot(index) = template {
            arguments[*index].union(self);
        } else {
            visit_selectable_children(template, |name, child| {
                self.field(name).contribute_template(child, arguments);
            });
        }
    }

    pub(super) fn from_template(template: &Type, parameter: &impl Fn(usize) -> Self) -> Self {
        if let Type::InferenceSlot(index) = template {
            return parameter(*index);
        }
        let mut fields = BTreeMap::new();
        visit_selectable_children(template, |name, child| {
            let evidence = Self::from_template(child, parameter);
            if !evidence.is_empty() {
                fields.entry(name.to_string()).or_insert(evidence);
            }
        });
        Self::with_owner(template, fields)
    }

    pub(super) fn for_reported_type(&self, reported: &Type) -> OperandEvidence {
        self.project_type(reported, false, &mut HashMap::new())
    }

    pub(super) fn for_contextual_record_type(&self, reported: &Type) -> OperandEvidence {
        self.project_type(reported, true, &mut HashMap::new())
    }

    fn project_type<'a>(
        &self,
        reported: &'a Type,
        retain_contrary_type: bool,
        projected: &mut HashMap<ReportedProjection<'a>, OperandEvidence>,
    ) -> OperandEvidence {
        // Preserve contrary evidence when contextual checking reports Int
        // (for example, a Bool field inside an expected {n: Int} record).
        // A later join must distinguish that field from an unwitnessed path.
        if self.has_int_conflict()
            || (retain_contrary_type && *reported == Type::int() && self.non_int)
        {
            return OperandEvidence {
                extra: self.clone(),
                ..OperandEvidence::unwitnessed()
            };
        }
        if *reported == Type::int() {
            return if self.established {
                OperandEvidence::default()
            } else {
                OperandEvidence::unwitnessed()
            };
        }
        if let Some((identity, args)) = nominal_arguments(reported) {
            if !self.field(&nominal_owner(identity)).established {
                return OperandEvidence::unwitnessed();
            }
            if args.is_empty() {
                return OperandEvidence::default();
            }
            let key = (identity, args.as_ptr(), self.fields.root());
            if let Some(evidence) = projected.get(&key) {
                return evidence.clone();
            }
            let evidence = self.project_fields(reported, retain_contrary_type, projected);
            projected.insert(key, evidence.clone());
            evidence
        } else if matches!(reported, Type::Record(_) | Type::Function { .. }) {
            self.project_fields(reported, retain_contrary_type, projected)
        } else if *reported == Type::Unknown {
            // A subsequent lexical read can fill this hole. Keep its origin
            // (notably the unwitnessed success of Err) across that completion.
            OperandEvidence {
                missing: ResultRecovery::whole(true),
                extra: self.clone(),
                diagnostic: None,
            }
        } else {
            OperandEvidence::default()
        }
    }

    fn project_fields<'a>(
        &self,
        reported: &'a Type,
        retain_contrary_type: bool,
        projected: &mut HashMap<ReportedProjection<'a>, OperandEvidence>,
    ) -> OperandEvidence {
        let mut evidence = Vec::new();
        let mut seen = std::collections::HashSet::new();
        visit_selectable_children(reported, |name, ty| {
            if !matches!(reported, Type::Record(_)) || seen.insert(name.to_string()) {
                let selected = self
                    .field(name)
                    .project_type(ty, retain_contrary_type, projected);
                if !selected.is_empty() {
                    evidence.push((name.to_string(), selected));
                }
            }
        });
        OperandEvidence::from_fields(evidence)
    }
}

// A projection cache is local to one reported type and immutable witness.
type WitnessPair = (
    *const FieldNode<IntBranchEvidence>,
    *const FieldNode<IntBranchEvidence>,
);
type ReportedProjection<'a> = (
    &'a str,
    *const Type,
    Option<*const FieldNode<IntBranchEvidence>>,
);

#[cfg(test)]
mod tests;
