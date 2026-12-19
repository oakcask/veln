use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use super::evidence_paths::{
    function_child, has_int_evidence_paths, nominal_arguments, nominal_owner,
    visit_selectable_children,
};
use super::{OperandEvidence, ResultRecovery, Type};

/// For each selectable path, some input must independently establish Int.
/// Absence of missing evidence in a branch is not enough: the branch may
/// have a different field type or may not contain the field at all.
#[derive(Clone, Default)]
pub(in crate::analysis::body) struct IntBranchEvidence {
    // At a result path this witnesses Int. A nominal owner key uses
    // the same bit to witness the declaration's identity.
    pub(super) established: bool,
    fields: Option<Arc<WitnessFields>>,
}

// Only diagnostic-only callable results use this step. Ordinary function
// evidence is keyed by the admitted signature's arity and parameter positions.
const DIAGNOSTIC_CALL_RESULT: &str = "<diagnostic call result>";

impl IntBranchEvidence {
    pub(super) fn diagnostic_callable_paths(ty: &Type) -> Self {
        let mut fields = BTreeMap::new();
        match ty {
            Type::Function { return_type, .. } => {
                let result = Self::observe_type(
                    return_type,
                    &ResultRecovery::default(),
                    &mut HashMap::new(),
                    true,
                );
                if !result.is_empty() {
                    fields.insert(DIAGNOSTIC_CALL_RESULT.into(), result);
                }
            }
            Type::Record(children) => {
                for (name, child) in children {
                    fields
                        .entry(name.clone())
                        .or_insert_with(|| Self::diagnostic_callable_paths(child));
                }
                fields.retain(|_, evidence| !evidence.is_empty());
            }
            _ => {}
        }
        Self::new(false, fields)
    }

    pub(super) fn new(established: bool, fields: BTreeMap<String, Self>) -> Self {
        Self {
            established,
            fields: (!fields.is_empty()).then(|| Arc::new(fields)),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.established && self.fields.is_none()
    }

    pub(super) fn field(&self, name: &str) -> Self {
        self.fields
            .as_ref()
            .and_then(|fields| fields.get(name))
            .cloned()
            .unwrap_or_default()
    }

    pub(super) fn diagnostic_call_result(&self) -> Self {
        self.field(DIAGNOSTIC_CALL_RESULT)
    }

    pub(super) fn union(&mut self, other: &Self) {
        self.established |= other.established;
        let Some(right) = &other.fields else { return };
        match &self.fields {
            None => self.fields = Some(right.clone()),
            Some(left) if !Arc::ptr_eq(left, right) => {
                self.fields = Some(Self::union_fields(left, right, &mut HashMap::new()));
            }
            _ => {}
        }
    }

    fn union_fields(
        left: &Arc<WitnessFields>,
        right: &Arc<WitnessFields>,
        joined: &mut HashMap<WitnessPair, Arc<WitnessFields>>,
    ) -> Arc<WitnessFields> {
        if Arc::ptr_eq(left, right) {
            return left.clone();
        }
        let key = (Arc::as_ptr(left), Arc::as_ptr(right));
        if let Some(fields) = joined.get(&key) {
            return fields.clone();
        }
        let mut fields = left.as_ref().clone();
        for (name, rhs) in right.iter() {
            let Some(lhs) = fields.get_mut(name) else {
                fields.insert(name.clone(), rhs.clone());
                continue;
            };
            lhs.established |= rhs.established;
            match (&lhs.fields, &rhs.fields) {
                (Some(a), Some(b)) => lhs.fields = Some(Self::union_fields(a, b, joined)),
                (None, Some(b)) => lhs.fields = Some(b.clone()),
                _ => {}
            }
        }
        let fields = Arc::new(fields);
        joined.insert(key, fields.clone());
        fields
    }

    pub(super) fn observe(&mut self, actual: &Type, missing: &ResultRecovery) {
        if *actual == Type::int() && !missing.is_whole() {
            self.established = true;
        } else {
            let observed = Self::observe_type(actual, missing, &mut HashMap::new(), false);
            self.union(&observed);
        }
    }

    fn observe_type<'a>(
        actual: &'a Type,
        missing: &ResultRecovery,
        clean: &mut HashMap<(&'a str, *const Type), Self>,
        diagnostic_callable: bool,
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
        let mut result = Self::new(
            false,
            Self::observe_fields(actual, missing, clean, diagnostic_callable),
        );
        if let Some((identity, _)) = nominal_arguments(actual) {
            result.observe_owner(identity);
        }
        if let Some(key) = key {
            clean.insert(key, result.clone());
        }
        result
    }

    fn observe_fields<'a>(
        actual: &'a Type,
        missing: &ResultRecovery,
        clean: &mut HashMap<(&'a str, *const Type), Self>,
        diagnostic_callable: bool,
    ) -> WitnessFields {
        let mut fields = BTreeMap::new();
        let mut seen = std::collections::HashSet::new();
        visit_selectable_children(actual, |name, ty| {
            if (!matches!(actual, Type::Record(_)) || seen.insert(name.to_string()))
                && has_int_evidence_paths(ty)
            {
                let field =
                    Self::observe_type(ty, &missing.field(name), clean, diagnostic_callable);
                if !field.is_empty() {
                    fields.insert(name.to_string(), field);
                }
            }
        });
        if diagnostic_callable
            && let Type::Function {
                params, variadic, ..
            } = actual
        {
            let arity = params.len();
            let variadic = variadic.is_some();
            let name = function_child(arity, variadic, arity + usize::from(variadic));
            if let Some(result) = fields.get(&name) {
                fields.insert(DIAGNOSTIC_CALL_RESULT.into(), result.clone());
            }
        }
        fields
    }

    fn observe_owner(&mut self, identity: &str) {
        let fields = self.fields.get_or_insert_with(Default::default);
        Arc::make_mut(fields)
            .entry(nominal_owner(identity))
            .or_default()
            .established = true;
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
        let mut observed = Self::new(*template == Type::int(), fields);
        if !observed.established
            && let Some((identity, _)) = nominal_arguments(template)
        {
            observed.observe_owner(identity);
        }
        observed
    }

    pub(super) fn for_reported_type(&self, reported: &Type) -> OperandEvidence {
        self.project_type(reported, &mut HashMap::new())
    }

    fn project_type<'a>(
        &self,
        reported: &'a Type,
        projected: &mut HashMap<ReportedProjection<'a>, OperandEvidence>,
    ) -> OperandEvidence {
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
            let key = (
                identity,
                args.as_ptr(),
                self.fields.as_ref().map(Arc::as_ptr),
            );
            if let Some(evidence) = projected.get(&key) {
                return evidence.clone();
            }
            let evidence = self.project_fields(reported, projected);
            projected.insert(key, evidence.clone());
            evidence
        } else if matches!(reported, Type::Record(_) | Type::Function { .. }) {
            self.project_fields(reported, projected)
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
        projected: &mut HashMap<ReportedProjection<'a>, OperandEvidence>,
    ) -> OperandEvidence {
        let mut evidence = Vec::new();
        let mut seen = std::collections::HashSet::new();
        visit_selectable_children(reported, |name, ty| {
            if !matches!(reported, Type::Record(_)) || seen.insert(name.to_string()) {
                let selected = self.field(name).project_type(ty, projected);
                if !selected.is_empty() {
                    evidence.push((name.to_string(), selected));
                }
            }
        });
        OperandEvidence::from_fields(evidence)
    }
}

// A projection cache is local to one reported type and immutable witness.
type WitnessFields = BTreeMap<String, IntBranchEvidence>;
type WitnessPair = (*const WitnessFields, *const WitnessFields);
type ReportedProjection<'a> = (&'a str, *const Type, Option<*const WitnessFields>);
