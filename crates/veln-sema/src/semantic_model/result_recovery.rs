use std::sync::{Arc, OnceLock};

mod fields;
use fields::RecoveryFields;

// Sparse result provenance is separate from both the diagnostic type and
// whole-expression acceptance. Clean values allocate nothing. A record can
// preserve an independent field while withholding a rejected sibling's shape.
#[derive(Clone, Debug, Default)]
pub(crate) struct ResultRecovery(Option<Arc<RecoveryNode>>);

#[derive(Clone, Debug)]
enum RecoveryNode {
    Whole(ValueRefusal),
    Fields(ValueRefusal, RecoveryFields),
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
                RecoveryFields::new(fields),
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
        let mut result = self.clone();
        result.union_assign(other);
        result
    }

    fn shares_root(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    // Share untouched paths even if previous bindings still hold all
    // earlier versions.
    pub(crate) fn union_assign(&mut self, other: &Self) {
        let Some(right) = &other.0 else {
            return;
        };
        let Some(left) = &mut self.0 else {
            self.0 = Some(right.clone());
            return;
        };
        if Arc::ptr_eq(left, right) {
            return;
        }
        match (left.as_ref(), right.as_ref()) {
            (RecoveryNode::Fields(_, _), RecoveryNode::Fields(right_refusal, right_fields)) => {
                let RecoveryNode::Fields(refusal, fields) = Arc::make_mut(left) else {
                    unreachable!();
                };
                *refusal |= *right_refusal;
                fields.union_assign(right_fields);
            }
            _ => *self = Self::whole(self.refusal() | other.refusal()),
        }
    }

    fn is_divisor_only(&self) -> bool {
        match self.0.as_deref() {
            Some(RecoveryNode::Whole(ValueRefusal::ZeroDivisor)) => true,
            Some(RecoveryNode::Fields(ValueRefusal::ZeroDivisor, fields)) => fields.only_divisors(),
            _ => false,
        }
    }

    pub(crate) fn only_divisor_refusals(&self) -> Self {
        if self.is_divisor_only() {
            return self.clone();
        }
        let mut divisors = Vec::new();
        if let Some(RecoveryNode::Fields(ValueRefusal::ZeroDivisor, fields)) = self.0.as_deref() {
            fields.visit(&mut |name, fact| {
                let fact = fact.only_divisor_refusals();
                if fact.has_recovery() {
                    divisors.push((name.to_string(), fact));
                }
            });
        }
        Self::record(divisors)
    }

    pub(crate) fn field(&self, name: &str) -> Self {
        match self.0.as_deref() {
            Some(RecoveryNode::Whole(_)) => self.clone(),
            Some(RecoveryNode::Fields(_, fields)) => fields.get(name),
            None => Self::default(),
        }
    }
}

#[cfg(test)]
mod tests;
