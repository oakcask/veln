use super::{
    RecoveryNode, ResultRecovery, ValueRefusal,
    fields::{FieldStep, RecoveryFields},
};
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
        let pending = match self.resolve(left, right) {
            Ok(fact) => return fact,
            Err(pending) => pending,
        };
        // Finish each pair in postorder. An AVL map bounds its own height,
        // not the number of nested payloads reached via common keys.
        let mut work = JoinWork::default();
        work.merge_pair(pending);
        while let Some(step) = work.pending.pop() {
            match step {
                Step::Payload(left, right) => match self.resolve(&left, &right) {
                    Ok(fact) => work.facts.push(fact),
                    Err(pending) => work.merge_pair(pending),
                },
                Step::Fields(step) => step.run(&mut work),
                Step::Remember(pair) => {
                    let fields = work.maps.pop().expect("joined field map");
                    work.facts.push(self.remember(pair, fields));
                }
            }
        }
        work.facts.pop().expect("joined recovery root")
    }

    fn resolve(
        &self,
        left: &ResultRecovery,
        right: &ResultRecovery,
    ) -> Result<ResultRecovery, PendingPair> {
        let (Some(a), Some(b)) = (&left.0, &right.0) else {
            return Ok(if left.0.is_some() { left } else { right }.clone());
        };
        if Arc::ptr_eq(a, b) {
            return Ok(left.clone());
        }
        // A whole refusal absorbs every selected path. Only field pairs can
        // require traversal or allocate a new result to keep shared.
        let refusal = left.refusal() | right.refusal();
        if left.is_whole() || right.is_whole() {
            return Ok(ResultRecovery::whole(refusal));
        }
        let (pa, pb) = (Arc::as_ptr(a), Arc::as_ptr(b));
        let key = if pa < pb { (pa, pb) } else { (pb, pa) };
        if let Some(result) = self.pairs.get(&key).and_then(|hit| hit.result.upgrade()) {
            return Ok(ResultRecovery(Some(result)));
        }
        Err(PendingPair {
            inputs: [a.clone(), b.clone()],
            key,
            refusal,
        })
    }

    fn remember(&mut self, pair: PendingPair, fields: RecoveryFields) -> ResultRecovery {
        // A weak input keeps its address reserved, not its value alive. A
        // result likewise belongs to its users, not to the cache. Sweep when
        // the table grows geometrically rather than on every join.
        if self.pairs.len() >= self.sweep_at {
            self.pairs.retain(|_, entry| entry.is_live());
            self.sweep_at = self.pairs.len().saturating_mul(2).max(64);
        }
        let result = RecoveryNode::fields(pair.refusal, fields);
        self.pairs.insert(
            pair.key,
            Joined {
                inputs: pair.inputs.each_ref().map(Arc::downgrade),
                result: Arc::downgrade(&result),
            },
        );
        ResultRecovery(Some(result))
    }
}

struct PendingPair {
    inputs: [Arc<RecoveryNode>; 2],
    key: PairKey,
    refusal: ValueRefusal,
}

enum Step {
    Payload(ResultRecovery, ResultRecovery),
    Fields(FieldStep),
    Remember(PendingPair),
}

#[derive(Default)]
pub(super) struct JoinWork {
    pending: Vec<Step>,
    pub(super) facts: Vec<ResultRecovery>,
    pub(super) maps: Vec<RecoveryFields>,
}

impl JoinWork {
    fn merge_pair(&mut self, pair: PendingPair) {
        let [left, right] = pair.inputs.each_ref().map(|root| match root.as_ref() {
            RecoveryNode::Fields { fields, .. } => fields.clone(),
            RecoveryNode::Whole(_) => unreachable!("only field pairs need traversal"),
        });
        self.pending.push(Step::Remember(pair));
        self.fields(FieldStep::Merge(left, right));
    }

    pub(super) fn fields(&mut self, step: FieldStep) {
        self.pending.push(Step::Fields(step));
    }

    pub(super) fn payload(&mut self, left: ResultRecovery, right: ResultRecovery) {
        self.pending.push(Step::Payload(left, right));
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
        let roots = [left, right, result].map(|fact| Arc::downgrade(fact.0.as_ref().unwrap()));
        assert!(roots.iter().all(|root| root.upgrade().is_none()));
    }
}
