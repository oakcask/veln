use super::evidence_fields::{EvidenceFields, FieldEvidence};
use super::*;

impl FieldEvidence for DiagnosticSelection {
    fn retains_unshared(&self) -> bool {
        match self {
            Self::Written(ty) => matches!(ty.as_ref(), Type::Function { .. }),
            Self::Fields(fields) => fields.entries.all_retain_unshared(),
            Self::Payloads(_) | Self::ResultSuccess(_) => false,
            Self::Conflict => true,
        }
    }
}

impl DiagnosticSelection {
    pub(super) fn agree(&self, other: &Self) -> Self {
        Agreement::default().agree(self, other)
    }

    pub(super) fn from_written(ty: &Type) -> Self {
        Self::Written(Arc::new(ty.clone()))
    }

    pub(super) fn call_result(&self) -> Option<Self> {
        match self {
            Self::Written(ty) => {
                let Type::Function { return_type, .. } = ty.as_ref() else {
                    return None;
                };
                Some(Self::from_written(return_type))
            }
            Self::Conflict => Some(Self::Conflict),
            _ => None,
        }
    }

    pub(super) fn independently_typed(&self, adts: &AdtRegistry) -> bool {
        match self {
            Self::Written(ty) => {
                crate::call_resolution::generic::can_supply_divisor_operand(ty, adts)
            }
            Self::Fields(fields) => *fields.independently_typed.get_or_init(|| {
                count_visit();
                fields
                    .entries
                    .iter()
                    .any(|(_, child)| child.independently_typed(adts))
            }),
            Self::Payloads(payloads) => *payloads.independently_typed.get_or_init(|| {
                count_visit();
                payloads
                    .selections
                    .values()
                    .any(|payload| payload.selection.independently_typed(adts))
            }),
            Self::ResultSuccess(success) => success.independently_typed(adts),
            Self::Conflict => false,
        }
    }

    // An ordinary non-integer arm is different from an unwitnessed type
    // filled in by context. In particular it can disqualify a written Int
    // where the join reported a recovery Int or an unknown type.
    pub(super) fn disqualify_int(self, ordinary: &IntBranchEvidence) -> Self {
        match self {
            Self::Written(ref ty) if **ty == Type::int() && ordinary.has_non_int_nominal_type() => {
                Self::Conflict
            }
            Self::ResultSuccess(success) => {
                let qualified = (*success)
                    .clone()
                    .disqualify_int(&ordinary.field(&result_success_path()));
                if qualified.key() == success.key() {
                    Self::ResultSuccess(success)
                } else {
                    Self::ResultSuccess(Arc::new(qualified))
                }
            }
            _ => self,
        }
    }

    pub(super) fn for_missing_paths(&self, missing: &ResultRecovery) -> Option<Self> {
        Projection::default().restrict(self, missing)
    }

    pub(super) fn fields(fields: BTreeMap<String, Self>) -> Option<Self> {
        Self::from_fields(EvidenceFields::new(fields))
    }

    fn from_fields(entries: EvidenceFields<Self>) -> Option<Self> {
        entries.root()?;
        Some(Self::Fields(Arc::new(DiagnosticFields {
            entries,
            independently_typed: OnceLock::new(),
        })))
    }

    fn key(&self) -> SelectionKey {
        match self {
            Self::Written(ty) => SelectionKey::Written(Arc::as_ptr(ty)),
            Self::Fields(fields) => SelectionKey::Fields(Arc::as_ptr(fields)),
            Self::Payloads(payloads) => SelectionKey::Payloads(Arc::as_ptr(payloads)),
            Self::ResultSuccess(success) => SelectionKey::ResultSuccess(Arc::as_ptr(success)),
            Self::Conflict => SelectionKey::Conflict,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum SelectionKey {
    Written(*const Type),
    Fields(*const DiagnosticFields),
    Payloads(*const DiagnosticPayloads),
    ResultSuccess(*const DiagnosticSelection),
    Conflict,
}

fn result_success_path() -> String {
    nominal_argument(Type::COMPILER_RESULT_IDENTITY, 0)
}

// Memoize against the input DAG, not the potentially much larger set of
// paths through it. Keep the inputs alive until the operation completes.
#[derive(Default)]
struct Agreement {
    compared:
        HashMap<(SelectionKey, SelectionKey), ([DiagnosticSelection; 2], DiagnosticSelection)>,
    written: HashMap<*const Type, DiagnosticSelection>,
    unshared: HashMap<SelectionKey, (DiagnosticSelection, Option<DiagnosticSelection>)>,
}

impl Agreement {
    fn agree(
        &mut self,
        left: &DiagnosticSelection,
        right: &DiagnosticSelection,
    ) -> DiagnosticSelection {
        let key = (left.key(), right.key());
        if key.0 == key.1 {
            return left.clone();
        }
        if let Some((_, result)) = self
            .compared
            .get(&key)
            .or_else(|| self.compared.get(&(key.1, key.0)))
        {
            return result.clone();
        }
        count_visit();
        let result = self.agree_selections(left, right);
        self.compared
            .insert(key, ([left.clone(), right.clone()], result.clone()));
        result
    }

    fn agree_selections(
        &mut self,
        left: &DiagnosticSelection,
        right: &DiagnosticSelection,
    ) -> DiagnosticSelection {
        use DiagnosticSelection as S;
        match (left, right) {
            (S::Written(left_ty), S::Written(right_ty)) if left_ty == right_ty => left.clone(),
            (S::Payloads(left), S::Payloads(right))
                if left.owner == right.owner && left.tag == right.tag =>
            {
                left.with_selections(|index, payload| {
                    let other = right.selections.get(&index)?;
                    Some(if payload.parameter == other.parameter {
                        self.agree(&payload.selection, &other.selection)
                    } else {
                        S::Conflict
                    })
                })
                .unwrap_or(S::Conflict)
            }
            (S::Written(ty), S::Payloads(payloads)) | (S::Payloads(payloads), S::Written(ty)) => {
                self.agree_written_payloads(ty, payloads)
                    .unwrap_or(S::Conflict)
            }
            (S::ResultSuccess(success), other) | (other, S::ResultSuccess(success)) => {
                self.agree_result_success(success, other)
            }
            _ => self.agree_records(left, right).unwrap_or(S::Conflict),
        }
    }

    fn agree_result_success(
        &mut self,
        success: &DiagnosticSelection,
        other: &DiagnosticSelection,
    ) -> DiagnosticSelection {
        use DiagnosticSelection as S;
        let other = if let Some((written, _)) =
            other.written_type().and_then(adt::propagation_result_parts)
        {
            Some(self.written(written))
        } else {
            other.compiler_ok_payload(&Type::Unknown).cloned()
        };
        other.map_or(S::Conflict, |other| {
            S::ResultSuccess(Arc::new(self.agree(success, &other)))
        })
    }

    fn agree_written_payloads(
        &mut self,
        ty: &Type,
        payloads: &DiagnosticPayloads,
    ) -> Option<DiagnosticSelection> {
        let (owner, arguments) = nominal_arguments(ty)?;
        if owner != payloads.owner || !tag_is_possible(ty, &payloads.tag) {
            return None;
        }
        // Each stored position is declared as exactly this parameter.
        payloads.with_selections(|_, payload| {
            let argument = self.written(arguments.get(payload.parameter)?);
            Some(self.agree(&payload.selection, &argument))
        })
    }

    fn written(&mut self, ty: &Type) -> DiagnosticSelection {
        // A borrowed child belongs to a written node retained by the caller
        // on the stack and by the comparison cache on return.
        self.written
            .entry(ty)
            .or_insert_with(|| DiagnosticSelection::from_written(ty))
            .clone()
    }

    fn record(&mut self, selection: &DiagnosticSelection) -> Option<Arc<DiagnosticFields>> {
        use DiagnosticSelection as S;
        match selection {
            S::Fields(fields) => Some(fields.clone()),
            S::Written(ty) if let Type::Record(fields) = ty.as_ref() => {
                let mut selected = BTreeMap::new();
                for (name, ty) in fields {
                    selected
                        .entry(name.clone())
                        .or_insert_with(|| self.written(ty));
                }
                if let Some(S::Fields(fields)) = S::fields(selected) {
                    Some(fields)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn agree_records(
        &mut self,
        left: &DiagnosticSelection,
        right: &DiagnosticSelection,
    ) -> Option<DiagnosticSelection> {
        let left = self.record(left)?;
        let right = self.record(right)?;
        // Shared-only fields must not force rebuilding the callable prefix.
        // Restrict each arm against the other's original map before merging.
        let mut unshared = |field: &DiagnosticSelection| self.for_unshared_field(field);
        let kept_left = left.entries.retain_for_union(&right.entries, &mut unshared);
        let kept_right = right.entries.retain_for_union(&left.entries, &mut unshared);
        let joined = kept_left.union(&kept_right, &mut |left, right| {
            let result = self.agree(left, right);
            (result.key() != left.key()).then_some(result)
        });
        DiagnosticSelection::from_fields(joined)
    }

    fn for_unshared_field(
        &mut self,
        selection: &DiagnosticSelection,
    ) -> Option<DiagnosticSelection> {
        if selection.retains_unshared() {
            return Some(selection.clone());
        }
        let key = selection.key();
        if let Some((_, result)) = self.unshared.get(&key) {
            return result.clone();
        }
        let result = self.record(selection).and_then(|record| {
            DiagnosticSelection::from_fields(
                record
                    .entries
                    .retain_for_union(&EvidenceFields::default(), &mut |child| {
                        self.for_unshared_field(child)
                    }),
            )
        });
        self.unshared
            .insert(key, (selection.clone(), result.clone()));
        result
    }
}

type ProjectionKey = (SelectionKey, Option<*const ()>);

struct ProjectedSelection {
    // Keep the nodes used as cache keys alive for this projection.
    _inputs: (DiagnosticSelection, ResultRecovery),
    result: Option<DiagnosticSelection>,
}

#[derive(Default)]
struct Projection {
    masked: HashMap<ProjectionKey, ProjectedSelection>,
}

impl Projection {
    fn restrict(
        &mut self,
        selection: &DiagnosticSelection,
        missing: &ResultRecovery,
    ) -> Option<DiagnosticSelection> {
        if missing.is_whole() {
            return Some(selection.clone());
        }
        if !missing.has_recovery() {
            return None;
        }
        let key = (selection.key(), missing.root_identity());
        if let Some(entry) = self.masked.get(&key) {
            return entry.result.clone();
        }
        count_visit();
        let result = self.restrict_paths(selection, missing);
        self.masked.insert(
            key,
            ProjectedSelection {
                _inputs: (selection.clone(), missing.clone()),
                result: result.clone(),
            },
        );
        result
    }

    fn restrict_paths(
        &mut self,
        selection: &DiagnosticSelection,
        missing: &ResultRecovery,
    ) -> Option<DiagnosticSelection> {
        use DiagnosticSelection as S;
        match selection {
            S::Written(ty) => Self::restrict_written(ty, missing),
            S::Conflict => Some(S::Conflict),
            S::Fields(fields) => S::fields(
                fields
                    .entries
                    .iter()
                    .filter_map(|(name, selected)| {
                        Some((
                            name.to_owned(),
                            self.restrict(selected, &missing.field(name))?,
                        ))
                    })
                    .collect(),
            ),
            S::ResultSuccess(success) => self
                .restrict(success, &missing.field(&result_success_path()))
                .map(|result| S::ResultSuccess(Arc::new(result))),
            S::Payloads(payloads) => payloads.with_selections(|_, payload| {
                self.restrict(
                    &payload.selection,
                    &missing.field(&nominal_argument(&payloads.owner, payload.parameter)),
                )
            }),
        }
    }

    fn restrict_written(ty: &Type, missing: &ResultRecovery) -> Option<DiagnosticSelection> {
        use DiagnosticSelection as S;
        if !missing.has_recovery() {
            return None;
        }
        if missing.is_whole() {
            return Some(S::from_written(ty));
        }
        if let Some((success, _)) = adt::propagation_result_parts(ty) {
            return Self::restrict_written(success, &missing.field(&result_success_path()))
                .map(|result| S::ResultSuccess(Arc::new(result)));
        }
        let Type::Record(fields) = ty else {
            return None;
        };
        let mut first = std::collections::HashSet::new();
        S::fields(
            fields
                .iter()
                .filter_map(|(name, ty)| {
                    if !first.insert(name) {
                        return None;
                    }
                    Some((
                        name.clone(),
                        Self::restrict_written(ty, &missing.field(name))?,
                    ))
                })
                .collect(),
        )
    }
}

#[cfg(test)]
thread_local! {
    static VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[inline]
fn count_visit() {
    #[cfg(test)]
    VISITS.with(|visits| visits.set(visits.get() + 1));
}

#[cfg(test)]
mod tests;
