use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

// Sparse result provenance is separate from both the diagnostic type and
// whole-expression acceptance. Clean values allocate nothing. A record can
// preserve an independent field while withholding a rejected sibling's shape.
#[derive(Clone, Debug, Default)]
pub(crate) struct ResultRecovery(Option<Arc<RecoveryNode>>);

#[derive(Debug)]
enum RecoveryNode {
    Whole(ValueRefusal),
    Fields(ValueRefusal, BTreeMap<String, ResultRecovery>),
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
            Some(RecoveryNode::Whole(refusal) | RecoveryNode::Fields(refusal, _)) => *refusal,
        }
    }

    pub(crate) fn record(fields: Vec<(String, Self)>) -> Self {
        if fields.is_empty() {
            Self::default()
        } else {
            let refusal = fields.iter().map(|(_, fact)| fact.refusal()).max().unwrap();
            Self(Some(Arc::new(RecoveryNode::Fields(
                refusal,
                fields.into_iter().collect(),
            ))))
        }
    }

    pub(crate) fn has_recovery(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn is_whole(&self) -> bool {
        matches!(self.0.as_deref(), Some(RecoveryNode::Whole(_)))
    }

    // A join with no independently admitted whole value must retain every
    // refused path. Clean siblings remain absent from the sparse result.
    pub(crate) fn union(&self, other: &Self) -> Self {
        match (self.0.as_deref(), other.0.as_deref()) {
            (None, _) => other.clone(),
            (_, None) => self.clone(),
            (Some(RecoveryNode::Whole(_)), _) | (_, Some(RecoveryNode::Whole(_))) => {
                Self::whole(self.refusal() | other.refusal())
            }
            (Some(RecoveryNode::Fields(_, left)), Some(RecoveryNode::Fields(_, right))) => {
                let mut fields = left.clone();
                for (name, fact) in right {
                    let entry = fields.entry(name.clone()).or_default();
                    *entry = entry.union(fact);
                }
                Self::record(fields.into_iter().collect())
            }
        }
    }

    pub(crate) fn only_divisor_refusals(&self) -> Self {
        match self.0.as_deref() {
            Some(RecoveryNode::Whole(ValueRefusal::ZeroDivisor)) => self.clone(),
            Some(RecoveryNode::Fields(ValueRefusal::ZeroDivisor, fields)) => Self::record(
                fields
                    .iter()
                    .filter_map(|(name, fact)| {
                        let fact = fact.only_divisor_refusals();
                        fact.has_recovery().then(|| (name.clone(), fact))
                    })
                    .collect(),
            ),
            _ => Self::default(),
        }
    }

    pub(crate) fn field(&self, name: &str) -> Self {
        match self.0.as_deref() {
            Some(RecoveryNode::Whole(_)) => self.clone(),
            Some(RecoveryNode::Fields(_, fields)) => fields.get(name).cloned().unwrap_or_default(),
            None => Self::default(),
        }
    }
}
