use super::*;

impl DiagnosticSelection {
    pub(super) fn agree(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Written(left), Self::Written(right)) => {
                if Arc::ptr_eq(left, right) || left == right {
                    self.clone()
                } else {
                    Self::agree_record_types(left, right)
                }
            }
            (Self::Written(ty), selection) | (selection, Self::Written(ty)) => {
                selection.agree_with_written(ty)
            }
            (Self::Fields(left), Self::Fields(right)) => {
                if Arc::ptr_eq(left, right) {
                    return self.clone();
                }
                Self::fields(left.iter().filter_map(|(name, selected)| {
                    Some((name.clone(), selected.agree(right.get(name)?)))
                }))
                .unwrap_or(Self::Conflict)
            }
            (Self::Payloads(left), Self::Payloads(right))
                if left.owner == right.owner && left.tag == right.tag =>
            {
                if Arc::ptr_eq(left, right) {
                    return self.clone();
                }
                left.with_selections(|index, payload| {
                    let other = right.selections.get(&index)?;
                    Some(if payload.parameter == other.parameter {
                        payload.selection.agree(&other.selection)
                    } else {
                        Self::Conflict
                    })
                })
                .unwrap_or(Self::Conflict)
            }
            _ => Self::Conflict,
        }
    }

    fn agree_record_types(left: &Type, right: &Type) -> Self {
        let (Type::Record(fields), Some(right)) = (left, Self::written_fields(right)) else {
            return Self::Conflict;
        };
        Self::fields(fields.iter().filter_map(|(name, left)| {
            let right = *right.get(name.as_str())?;
            let selection = if left == right {
                Self::from_written(left)
            } else {
                Self::agree_record_types(left, right)
            };
            Some((name.clone(), selection))
        }))
        .unwrap_or(Self::Conflict)
    }

    fn agree_with_written(&self, ty: &Type) -> Self {
        match self {
            Self::Written(own) if **own == *ty => self.clone(),
            Self::Written(own) => Self::agree_record_types(own, ty),
            Self::Fields(fields) => {
                let Some(written) = Self::written_fields(ty) else {
                    return Self::Conflict;
                };
                Self::fields(fields.iter().filter_map(|(name, selected)| {
                    Some((
                        name.clone(),
                        selected.agree_with_written(written.get(name.as_str())?),
                    ))
                }))
                .unwrap_or(Self::Conflict)
            }
            Self::Payloads(payloads) => {
                let Some((owner, arguments)) = nominal_arguments(ty) else {
                    return Self::Conflict;
                };
                if owner != payloads.owner || !tag_is_possible(ty, &payloads.tag) {
                    return Self::Conflict;
                }
                // Each stored payload is declared as exactly this parameter.
                payloads
                    .with_selections(|_, payload| {
                        Some(
                            payload
                                .selection
                                .agree_with_written(arguments.get(payload.parameter)?),
                        )
                    })
                    .unwrap_or(Self::Conflict)
            }
            _ => Self::Conflict,
        }
    }

    fn written_fields(ty: &Type) -> Option<BTreeMap<&str, &Type>> {
        let Type::Record(fields) = ty else {
            return None;
        };
        let mut by_name = BTreeMap::new();
        for (name, ty) in fields {
            by_name.entry(name.as_str()).or_insert(ty);
        }
        Some(by_name)
    }

    fn from_written(ty: &Type) -> Self {
        Self::Written(Arc::new(ty.clone()))
    }

    pub(super) fn independently_typed(&self) -> bool {
        match self {
            Self::Written(_) => true,
            Self::Fields(fields) => fields.values().any(Self::independently_typed),
            Self::Payloads(payloads) => payloads
                .selections
                .values()
                .any(|payload| payload.selection.independently_typed()),
            Self::Conflict => false,
        }
    }

    pub(super) fn for_missing_paths(&self, missing: &ResultRecovery) -> Option<Self> {
        if missing.is_whole() {
            return Some(self.clone());
        }
        if !missing.has_recovery() {
            return None;
        }
        match self {
            Self::Written(ty) => Self::restrict_written(ty, missing),
            Self::Conflict => Some(Self::Conflict),
            Self::Fields(fields) => Self::fields(fields.iter().filter_map(|(name, selected)| {
                Some((
                    name.clone(),
                    selected.for_missing_paths(&missing.field(name))?,
                ))
            })),
            Self::Payloads(payloads) => payloads.with_selections(|_, payload| {
                payload.selection.for_missing_paths(
                    &missing.field(&nominal_argument(&payloads.owner, payload.parameter)),
                )
            }),
        }
    }

    fn restrict_written(ty: &Type, missing: &ResultRecovery) -> Option<Self> {
        if missing.is_whole() {
            return Some(Self::from_written(ty));
        }
        let Type::Record(fields) = ty else {
            return None;
        };
        if !missing.has_recovery() {
            return None;
        }
        Self::fields(fields.iter().filter_map(|(name, ty)| {
            Some((
                name.clone(),
                Self::restrict_written(ty, &missing.field(name))?,
            ))
        }))
    }

    fn fields(fields: impl Iterator<Item = (String, Self)>) -> Option<Self> {
        let fields: BTreeMap<_, _> = fields.collect();
        (!fields.is_empty()).then(|| Self::Fields(Arc::new(fields)))
    }
}
