use super::{RecoveryNode, ResultRecovery, ValueRefusal, fields::RecoveryFields};
use std::collections::HashMap;
use std::sync::{Arc, Weak};

/// Shares the union of two immutable recovery roots in one lexical inference
/// session. Use the same table for recursive payloads and later joins of locals.
#[derive(Default)]
pub(crate) struct RecoveryJoins {
    pairs: HashMap<PairKey, Joined>,
    sweep_at: usize,
}

type PairKey = (*const RecoveryNode, *const RecoveryNode);

struct Joined {
    inputs: [Weak<RecoveryNode>; 2],
    result: Weak<RecoveryNode>,
}

impl Joined {
    fn is_live(&self) -> bool {
        self.result.strong_count() != 0 && self.inputs.iter().all(|root| root.strong_count() != 0)
    }
}

impl RecoveryJoins {
    pub(crate) fn union_assign(&mut self, left: &mut ResultRecovery, right: &ResultRecovery) {
        *left = self.union(left, right);
    }

    pub(crate) fn union(
        &mut self,
        left: &ResultRecovery,
        right: &ResultRecovery,
    ) -> ResultRecovery {
        let (Some(a), Some(b)) = (&left.0, &right.0) else {
            return if left.0.is_some() { left } else { right }.clone();
        };
        if Arc::ptr_eq(a, b) {
            return left.clone();
        }
        // A whole refusal absorbs every selected path. Only field pairs can
        // require traversal or allocate a new result to keep shared.
        let (RecoveryNode::Fields { fields: af, .. }, RecoveryNode::Fields { fields: bf, .. }) =
            (a.as_ref(), b.as_ref())
        else {
            return ResultRecovery::whole(left.refusal() | right.refusal());
        };
        self.union_fields([a, b], left.refusal() | right.refusal(), af, bf)
    }

    fn union_fields(
        &mut self,
        inputs: [&Arc<RecoveryNode>; 2],
        refusal: ValueRefusal,
        left: &RecoveryFields,
        right: &RecoveryFields,
    ) -> ResultRecovery {
        let (pa, pb) = (Arc::as_ptr(inputs[0]), Arc::as_ptr(inputs[1]));
        let key = if pa < pb { (pa, pb) } else { (pb, pa) };
        if let Some(result) = self.pairs.get(&key).and_then(|hit| hit.result.upgrade()) {
            return ResultRecovery(Some(result));
        }
        // A weak input keeps its address reserved, not its value alive. A
        // result likewise belongs to its users, not to the cache. Sweep when
        // the table grows geometrically to bound dead entries without walking
        // the table at each join (including recursive joins).
        if self.pairs.len() >= self.sweep_at {
            self.pairs.retain(|_, entry| entry.is_live());
            self.sweep_at = self.pairs.len().saturating_mul(2).max(64);
        }
        let mut fields = left.clone();
        fields.union_assign(right, self);
        let result = RecoveryNode::fields(refusal, fields);
        self.pairs.insert(
            key,
            Joined {
                inputs: inputs.map(Arc::downgrade),
                result: Arc::downgrade(&result),
            },
        );
        ResultRecovery(Some(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_cache_shares_live_results_without_owning_values() {
        let field = |name: &str| {
            ResultRecovery::record(vec![(
                name.into(),
                ResultRecovery::whole(ValueRefusal::ZeroDivisor),
            )])
        };
        let mut joins = RecoveryJoins::default();
        let left = field("left");
        let right = field("right");
        let result = joins.union(&left, &right);
        assert!(result.shares_root(&joins.union(&right, &left)));

        for _ in 0..256 {
            let temporary = field("temporary");
            let combined = joins.union(&left, &temporary);
            assert!(!combined.field("right").has_recovery());
            assert!(combined.field("temporary").has_recovery());
        }
        assert!(joins.pairs.len() <= 64, "dead cache entries accumulate");
        assert!(result.shares_root(&joins.union(&left, &right)));
        let roots = [left, right, result].map(|fact| Arc::downgrade(&fact.0.unwrap()));
        assert!(roots.iter().all(|root| root.upgrade().is_none()));
    }
}
