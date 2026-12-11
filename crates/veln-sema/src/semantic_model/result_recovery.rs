use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

// Sparse result provenance is separate from both the diagnostic type and
// whole-expression acceptance. Clean values allocate nothing. A record can
// preserve an independent field while withholding a rejected sibling's shape.
#[derive(Clone, Debug, Default)]
pub(crate) struct ResultRecovery(Option<Arc<RecoveryNode>>);

#[derive(Debug)]
enum RecoveryNode {
    Whole,
    Fields(BTreeMap<String, ResultRecovery>),
}

impl ResultRecovery {
    pub(crate) fn whole(rejected: bool) -> Self {
        static WHOLE: OnceLock<Arc<RecoveryNode>> = OnceLock::new();
        Self(rejected.then(|| WHOLE.get_or_init(|| Arc::new(RecoveryNode::Whole)).clone()))
    }

    pub(crate) fn record(fields: Vec<(String, Self)>) -> Self {
        if fields.is_empty() {
            Self::default()
        } else {
            Self(Some(Arc::new(RecoveryNode::Fields(
                fields.into_iter().collect(),
            ))))
        }
    }

    pub(crate) fn has_recovery(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn is_whole(&self) -> bool {
        matches!(self.0.as_deref(), Some(RecoveryNode::Whole))
    }

    // A join with no independently admitted whole value must retain every
    // refused path. Clean siblings remain absent from the sparse result.
    pub(crate) fn union(&self, other: &Self) -> Self {
        match (self.0.as_deref(), other.0.as_deref()) {
            (None, _) => other.clone(),
            (_, None) => self.clone(),
            (Some(RecoveryNode::Whole), _) | (_, Some(RecoveryNode::Whole)) => Self::whole(true),
            (Some(RecoveryNode::Fields(left)), Some(RecoveryNode::Fields(right))) => {
                let mut fields = left.clone();
                for (name, fact) in right {
                    let entry = fields.entry(name.clone()).or_default();
                    *entry = entry.union(fact);
                }
                Self::record(fields.into_iter().collect())
            }
        }
    }

    pub(crate) fn field(&self, name: &str) -> Self {
        match self.0.as_deref() {
            Some(RecoveryNode::Whole) => self.clone(),
            Some(RecoveryNode::Fields(fields)) => fields.get(name).cloned().unwrap_or_default(),
            None => Self::default(),
        }
    }
}
