use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

// Sparse result provenance is separate from both the diagnostic type and
// whole-expression acceptance. Clean values allocate nothing. A record can
// preserve an independent field while withholding a rejected sibling's shape.
#[derive(Clone, Debug, Default)]
pub(crate) struct ResultRecovery(Option<Arc<RecoveryNode>>);

#[derive(Debug)]
enum RecoveryNode {
    Whole(WholeRefusal),
    Fields {
        fields: BTreeMap<String, ResultRecovery>,
        divisor: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WholeRefusal {
    Other,
    Divisor,
    DivisorStatement,
}

impl ResultRecovery {
    pub(crate) fn whole(rejected: bool) -> Self {
        static WHOLE: OnceLock<Arc<RecoveryNode>> = OnceLock::new();
        Self(rejected.then(|| {
            WHOLE
                .get_or_init(|| Arc::new(RecoveryNode::Whole(WholeRefusal::Other)))
                .clone()
        }))
    }

    pub(crate) fn divisor() -> Self {
        static DIVISOR: OnceLock<Arc<RecoveryNode>> = OnceLock::new();
        Self(Some(
            DIVISOR
                .get_or_init(|| Arc::new(RecoveryNode::Whole(WholeRefusal::Divisor)))
                .clone(),
        ))
    }

    pub(crate) fn divisor_statement() -> Self {
        static STATEMENT: OnceLock<Arc<RecoveryNode>> = OnceLock::new();
        Self(Some(
            STATEMENT
                .get_or_init(|| Arc::new(RecoveryNode::Whole(WholeRefusal::DivisorStatement)))
                .clone(),
        ))
    }

    pub(crate) fn is_divisor_statement(&self) -> bool {
        matches!(
            self.0.as_deref(),
            Some(RecoveryNode::Whole(WholeRefusal::DivisorStatement))
        )
    }

    pub(crate) fn has_divisor_refusal(&self) -> bool {
        match self.0.as_deref() {
            Some(RecoveryNode::Whole(reason)) => *reason != WholeRefusal::Other,
            Some(RecoveryNode::Fields { divisor, .. }) => *divisor,
            None => false,
        }
    }

    // An operation consuming a whole input needs more than a clean field.
    pub(crate) fn required(&self) -> Self {
        match self.0.as_deref() {
            Some(RecoveryNode::Fields { divisor: true, .. }) => Self::divisor(),
            Some(RecoveryNode::Fields { divisor: false, .. }) => Self::whole(true),
            _ => self.clone(),
        }
    }

    pub(crate) fn record(fields: Vec<(String, Self)>) -> Self {
        if fields.is_empty() {
            Self::default()
        } else {
            let fields: BTreeMap<_, _> = fields.into_iter().collect();
            let divisor = fields.values().any(Self::has_divisor_refusal);
            Self(Some(Arc::new(RecoveryNode::Fields { fields, divisor })))
        }
    }

    pub(crate) fn has_recovery(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn is_divisor_whole(&self) -> bool {
        self.is_whole() && self.has_divisor_refusal()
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
                if self.is_divisor_statement() || other.is_divisor_statement() {
                    Self::divisor_statement()
                } else if self.has_divisor_refusal() || other.has_divisor_refusal() {
                    Self::divisor()
                } else {
                    Self::whole(true)
                }
            }
            (
                Some(RecoveryNode::Fields { fields: left, .. }),
                Some(RecoveryNode::Fields { fields: right, .. }),
            ) => {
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
            Some(RecoveryNode::Whole(_)) => self.clone(),
            Some(RecoveryNode::Fields { fields, .. }) => {
                fields.get(name).cloned().unwrap_or_default()
            }
            None => Self::default(),
        }
    }
}
