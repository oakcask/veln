use std::sync::{Arc, OnceLock};

mod fields;
mod joins;
use fields::RecoveryFields;
#[cfg(test)]
pub(crate) use fields::take_field_work;
pub(crate) use joins::RecoveryJoins;

// Sparse result provenance is separate from both the diagnostic type and
// whole-expression acceptance. Clean values allocate nothing. A record can
// preserve an independent field while withholding a rejected sibling's shape.
#[derive(Clone, Debug, Default)]
pub(crate) struct ResultRecovery(Option<Arc<RecoveryNode>>);

#[derive(Debug)]
enum RecoveryNode {
    Whole(ValueRefusal),
    Fields {
        refusal: ValueRefusal,
        fields: RecoveryFields,
        divisors: OnceLock<ResultRecovery>,
    },
}

impl RecoveryNode {
    fn fields(refusal: ValueRefusal, fields: RecoveryFields) -> Arc<Self> {
        Arc::new(Self::Fields {
            refusal,
            fields,
            divisors: OnceLock::new(),
        })
    }
}

/// A zero-divisor result is not an open contextual hole: a caller's expected
/// type cannot resolve it. Ordinary recovery can still accept independent
/// context (for example, for a wrapper around an uncommitted generic call).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ValueRefusal {
    #[default]
    None,
    Recovery,
    ZeroDivisor,
}

impl std::ops::BitOrAssign for ValueRefusal {
    fn bitor_assign(&mut self, other: Self) {
        *self = (*self).max(other);
    }
}

impl std::ops::BitOr for ValueRefusal {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        self.max(other)
    }
}

impl From<bool> for ValueRefusal {
    fn from(rejected: bool) -> Self {
        if rejected { Self::Recovery } else { Self::None }
    }
}

impl ResultRecovery {
    pub(crate) fn whole(refusal: impl Into<ValueRefusal>) -> Self {
        static RECOVERY: OnceLock<Arc<RecoveryNode>> = OnceLock::new();
        static ZERO_DIVISOR: OnceLock<Arc<RecoveryNode>> = OnceLock::new();
        let refusal = refusal.into();
        let shared = match refusal {
            ValueRefusal::None => return Self::default(),
            ValueRefusal::Recovery => &RECOVERY,
            ValueRefusal::ZeroDivisor => &ZERO_DIVISOR,
        };
        Self(Some(
            shared
                .get_or_init(|| Arc::new(RecoveryNode::Whole(refusal)))
                .clone(),
        ))
    }

    pub(crate) fn refusal(&self) -> ValueRefusal {
        match self.0.as_deref() {
            None => ValueRefusal::None,
            Some(RecoveryNode::Whole(refusal) | RecoveryNode::Fields { refusal, .. }) => *refusal,
        }
    }

    pub(crate) fn record(fields: Vec<(String, Self)>) -> Self {
        if fields.is_empty() {
            Self::default()
        } else {
            let refusal = fields.iter().map(|(_, fact)| fact.refusal()).max().unwrap();
            Self(Some(RecoveryNode::fields(
                refusal,
                RecoveryFields::new(fields),
            )))
        }
    }

    pub(crate) fn has_recovery(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn is_whole(&self) -> bool {
        matches!(self.0.as_deref(), Some(RecoveryNode::Whole(_)))
    }

    pub(crate) fn shares_root(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    fn is_divisor_only(&self) -> bool {
        match self.0.as_deref() {
            Some(RecoveryNode::Whole(ValueRefusal::ZeroDivisor)) => true,
            Some(RecoveryNode::Fields {
                refusal: ValueRefusal::ZeroDivisor,
                fields,
                ..
            }) => fields.only_divisors(),
            _ => false,
        }
    }

    pub(crate) fn only_divisor_refusals(&self) -> Self {
        if self.is_divisor_only() {
            return self.clone();
        }
        let Some(RecoveryNode::Fields {
            refusal: ValueRefusal::ZeroDivisor,
            fields,
            divisors,
        }) = self.0.as_deref()
        else {
            return Self::default();
        };
        // A mixed node may appear on many paths or in many branches. Its
        // projection belongs to the input node and points only to projected
        // descendants or already pure subgraphs, never back to the input.
        divisors
            .get_or_init(|| {
                let mut projected = Vec::new();
                fields.visit(&mut |name, fact| {
                    let fact = fact.only_divisor_refusals();
                    if fact.has_recovery() {
                        projected.push((name.to_string(), fact));
                    }
                });
                Self::record(projected)
            })
            .clone()
    }

    pub(crate) fn field(&self, name: &str) -> Self {
        match self.0.as_deref() {
            Some(RecoveryNode::Whole(_)) => self.clone(),
            Some(RecoveryNode::Fields { fields, .. }) => fields.get(name),
            None => Self::default(),
        }
    }
}

#[cfg(test)]
impl ResultRecovery {
    pub(crate) fn count_nodes<'a>(roots: impl IntoIterator<Item = &'a Self>) -> usize {
        let mut seen = std::collections::HashSet::new();
        for root in roots {
            root.collect_nodes(&mut seen);
        }
        seen.len()
    }

    fn collect_nodes(&self, seen: &mut std::collections::HashSet<*const ()>) {
        if let Some(node) = &self.0
            && seen.insert(Arc::as_ptr(node).cast())
            && let RecoveryNode::Fields {
                fields, divisors, ..
            } = node.as_ref()
        {
            fields.collect_nodes(seen);
            if let Some(projection) = divisors.get() {
                projection.collect_nodes(seen);
            }
        }
    }
}

#[cfg(test)]
mod tests;
