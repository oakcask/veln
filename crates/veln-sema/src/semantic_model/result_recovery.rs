use std::sync::{Arc, OnceLock};

mod fields;
mod joins;
use fields::RecoveryFields;
#[cfg(test)]
pub(crate) use fields::take_field_work;
use joins::DeferredJoin;
pub(crate) use joins::RecoveryJoins;
#[cfg(test)]
pub(crate) use joins::take_deferred_work;

// Sparse result provenance is separate from both the diagnostic type and
// whole-expression acceptance. Clean values allocate nothing. A record can
// preserve an independent field while withholding a rejected sibling's shape.
#[derive(Clone, Debug, Default)]
pub(crate) struct ResultRecovery(Option<Arc<RecoveryNode>>);

#[derive(Debug)]
enum RecoveryNode {
    Whole(ValueRefusal),
    Deferred(DeferredJoin),
    Fields {
        refusal: ValueRefusal,
        fields: RecoveryFields,
        divisors: OnceLock<ResultRecovery>,
    },
}

impl RecoveryNode {
    fn has_divisor(&self) -> bool {
        match self {
            Self::Whole(refusal) => *refusal == ValueRefusal::ZeroDivisor,
            Self::Fields { fields, .. } => fields.has_divisor(),
            Self::Deferred(join) => join.has_divisor,
        }
    }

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
            Some(RecoveryNode::Deferred(join)) => join.refusal,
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

    // A projection cache uses this key only while retaining the input mask.
    pub(crate) fn root_identity(&self) -> Option<*const ()> {
        self.0.as_ref().map(|node| Arc::as_ptr(node).cast())
    }

    pub(crate) fn shares_root(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    fn has_divisor(&self) -> bool {
        self.0.as_deref().is_some_and(RecoveryNode::has_divisor)
    }

    fn is_divisor_only(&self) -> bool {
        match self.0.as_deref() {
            Some(RecoveryNode::Whole(ValueRefusal::ZeroDivisor)) => true,
            Some(RecoveryNode::Fields {
                refusal: ValueRefusal::ZeroDivisor,
                fields,
                ..
            }) => fields.only_divisors(),
            Some(RecoveryNode::Deferred(join)) => join.only_divisors,
            _ => false,
        }
    }

    fn divisor_projection(&self) -> DivisorProjection<'_> {
        if !self.has_divisor() {
            return DivisorProjection::Ready(&NO_RECOVERY);
        }
        if self.is_divisor_only() {
            return DivisorProjection::Ready(self);
        }
        match self.0.as_deref() {
            Some(RecoveryNode::Fields {
                refusal: ValueRefusal::ZeroDivisor,
                fields,
                divisors,
            }) => match divisors.get() {
                Some(cached) => DivisorProjection::Ready(cached),
                None => DivisorProjection::Pending(fields, divisors),
            },
            Some(RecoveryNode::Deferred(join)) => {
                DivisorProjection::Ready(join.divisors.get_or_init(|| join.project()))
            }
            _ => unreachable!("only mixed divisor paths need projection"),
        }
    }

    pub(crate) fn only_divisor_refusals(&self) -> Self {
        let root = match self.divisor_projection() {
            DivisorProjection::Ready(result) => return result.clone(),
            DivisorProjection::Pending(_, cache) => cache,
        };
        // Finish a mixed node only after its children have projections. A
        // flat sequence of bindings can create an arbitrarily deep graph,
        // so keep this postorder traversal off the native stack.
        enum Work<'a> {
            Visit(&'a ResultRecovery),
            Finish(&'a RecoveryFields, &'a OnceLock<ResultRecovery>),
        }
        let mut work = vec![Work::Visit(self)];
        while let Some(next) = work.pop() {
            match next {
                Work::Visit(node) => {
                    if let DivisorProjection::Pending(fields, cache) = node.divisor_projection() {
                        work.push(Work::Finish(fields, cache));
                        fields.visit(&mut |_, child| {
                            if matches!(child.divisor_projection(), DivisorProjection::Pending(..))
                            {
                                work.push(Work::Visit(child));
                            }
                        });
                    }
                }
                Work::Finish(fields, cache) => {
                    // The cache belongs to the input and points only at
                    // projected descendants or already pure subgraphs.
                    cache.get_or_init(|| {
                        let mut projected = Vec::new();
                        fields.visit(&mut |name, child| {
                            let fact = child.divisor_projection().ready();
                            if fact.has_recovery() {
                                projected.push((name.to_string(), fact.clone()));
                            }
                        });
                        Self::record(projected)
                    });
                }
            }
        }
        root.get().expect("root projection finished").clone()
    }

    pub(crate) fn field(&self, name: &str) -> Self {
        match self.0.as_deref() {
            Some(RecoveryNode::Whole(_)) => self.clone(),
            Some(RecoveryNode::Fields { fields, .. }) => fields.get(name),
            Some(RecoveryNode::Deferred(join)) => join.field(name),
            None => Self::default(),
        }
    }
}

impl Drop for ResultRecovery {
    fn drop(&mut self) {
        let Some(mut node) = self.0.take().and_then(Arc::into_inner) else {
            return;
        };
        // Release only uniquely owned nodes. Move both field payloads and
        // initialized projections onto the same work list, so the last
        // owner of a deep graph needs no corresponding native stack.
        let mut work = Vec::new();
        loop {
            match node {
                RecoveryNode::Whole(_) => {}
                RecoveryNode::Deferred(join) => join.release(&mut work),
                RecoveryNode::Fields {
                    fields, divisors, ..
                } => {
                    fields.release(&mut work);
                    if let Some(mut projected) = divisors.into_inner() {
                        work.extend(projected.0.take());
                    }
                }
            }
            let Some(next) = std::iter::from_fn(|| work.pop()).find_map(Arc::into_inner) else {
                break;
            };
            node = next;
        }
    }
}

static NO_RECOVERY: ResultRecovery = ResultRecovery(None);

enum DivisorProjection<'a> {
    Ready(&'a ResultRecovery),
    Pending(&'a RecoveryFields, &'a OnceLock<ResultRecovery>),
}

impl<'a> DivisorProjection<'a> {
    fn ready(self) -> &'a ResultRecovery {
        match self {
            Self::Ready(result) => result,
            Self::Pending(..) => unreachable!("child projection must finish before its parent"),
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
        {
            match node.as_ref() {
                RecoveryNode::Whole(_) => {}
                RecoveryNode::Deferred(join) => join.collect_nodes(seen),
                RecoveryNode::Fields {
                    fields, divisors, ..
                } => {
                    fields.collect_nodes(seen);
                    if let Some(projection) = divisors.get() {
                        projection.collect_nodes(seen);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
