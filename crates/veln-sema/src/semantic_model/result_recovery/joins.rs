use super::{
    RecoveryNode, ResultRecovery, ValueRefusal, deferred::DeferredJoin, fields::RecoveryFields,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Weak};

/// Shares unions of immutable recovery roots without owning their values.
#[derive(Debug, Default)]
pub(crate) struct RecoveryJoins {
    pairs: HashMap<PairKey, Joined>,
    sweep_at: usize,
}

type PairKey = ([usize; 2], bool);

fn pair_addresses(a: &Arc<RecoveryNode>, b: &Arc<RecoveryNode>) -> [usize; 2] {
    let (a, b) = (Arc::as_ptr(a).addr(), Arc::as_ptr(b).addr());
    [a.min(b), a.max(b)]
}

#[derive(Debug)]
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
        let key = match self.resolve(left, right, false) {
            Ok(fact) => return fact,
            Err(key) => key,
        };
        // Preserve persistent AVL updates for immediate (possibly wide)
        // maps, but never recursively merge their payloads.
        let result = match (left.0.as_deref(), right.0.as_deref()) {
            (
                Some(RecoveryNode::Fields { fields: a, .. }),
                Some(RecoveryNode::Fields { fields: b, .. }),
            ) => RecoveryNode::fields(
                left.refusal() | right.refusal(),
                RecoveryFields::merge(a.clone(), b.clone(), &mut |a, b| self.defer(a, b, false)),
            ),
            _ => DeferredJoin::new_root(left, right, false),
        };
        self.remember(key, left, right, result)
    }

    pub(super) fn defer(
        &mut self,
        left: &ResultRecovery,
        right: &ResultRecovery,
        divisors_only: bool,
    ) -> ResultRecovery {
        let key = match self.resolve(left, right, divisors_only) {
            Ok(fact) => return fact,
            Err(key) => key,
        };
        let root = DeferredJoin::new_root(left, right, divisors_only);
        if divisors_only && !root.has_divisor() {
            return ResultRecovery::default();
        }
        self.remember(key, left, right, root)
    }

    fn resolve(
        &self,
        left: &ResultRecovery,
        right: &ResultRecovery,
        divisors_only: bool,
    ) -> Result<ResultRecovery, PairKey> {
        let project = |fact: &ResultRecovery| {
            if divisors_only {
                fact.only_divisor_refusals()
            } else {
                fact.clone()
            }
        };
        let (Some(a), Some(b)) = (&left.0, &right.0) else {
            return Ok(project(if left.0.is_some() { left } else { right }));
        };
        if Arc::ptr_eq(a, b) {
            return Ok(project(left));
        }
        // Absorb before projecting: an ordinary whole refusal can spread a
        // sibling's path-specific zero refusal to every selection.
        let refusal = left.refusal() | right.refusal();
        if left.is_whole() || right.is_whole() {
            return Ok(project(&ResultRecovery::whole(refusal)));
        }
        if divisors_only && refusal != ValueRefusal::ZeroDivisor {
            return Ok(ResultRecovery::default());
        }
        let key = (pair_addresses(a, b), divisors_only);
        if let Some(result) = self.pairs.get(&key).and_then(|hit| hit.result.upgrade()) {
            return Ok(ResultRecovery(Some(result)));
        }
        Err(key)
    }

    fn remember(
        &mut self,
        key: PairKey,
        left: &ResultRecovery,
        right: &ResultRecovery,
        result: Arc<RecoveryNode>,
    ) -> ResultRecovery {
        // Weak inputs reserve addresses without keeping values alive. Sweep
        // when the table grows geometrically rather than on every join.
        if self.pairs.len() >= self.sweep_at {
            self.pairs.retain(|_, entry| entry.is_live());
            self.sweep_at = self.pairs.len().saturating_mul(2).max(64);
        }
        self.pairs.insert(
            key,
            Joined {
                inputs: [left, right].map(|fact| Arc::downgrade(fact.0.as_ref().unwrap())),
                result: Arc::downgrade(&result),
            },
        );
        ResultRecovery(Some(result))
    }
}

/// Duplicate source labels can leave a zero at the root summary even after
/// the last field payload overwrites its path. A lazy union has a zero path
/// if either input already has one, or if a whole refusal absorbs such a
/// summary at a shared path. Only the latter, malformed-input case needs a
/// search. A promotion witnesses two source paths, not a subset of branches.
pub(super) fn has_joined_divisor(left: &ResultRecovery, right: &ResultRecovery) -> bool {
    if left.has_divisor() || right.has_divisor() {
        return true;
    }
    if (left.refusal() | right.refusal()) != ValueRefusal::ZeroDivisor {
        return false;
    }
    let mut seen = HashSet::new();
    let mut work = vec![(left.clone(), right.clone())];
    while let Some((left, right)) = work.pop() {
        let (Some(a), Some(b)) = (&left.0, &right.0) else {
            continue;
        };
        if (left.refusal() | right.refusal()) != ValueRefusal::ZeroDivisor
            || Arc::ptr_eq(a, b)
            || !seen.insert(pair_addresses(a, b))
        {
            continue;
        }
        match (a.as_ref(), b.as_ref()) {
            (RecoveryNode::Whole(_), _) | (_, RecoveryNode::Whole(_)) => return true,
            (RecoveryNode::Deferred(join), _) => {
                work.extend(
                    join.inputs
                        .iter()
                        .map(|child| (child.clone(), right.clone())),
                );
            }
            (_, RecoveryNode::Deferred(join)) => {
                work.extend(
                    join.inputs
                        .iter()
                        .map(|child| (left.clone(), child.clone())),
                );
            }
            (RecoveryNode::Fields { fields: a, .. }, RecoveryNode::Fields { fields: b, .. }) => {
                a.visit(&mut |name, field| work.push((field.clone(), b.get(name))));
            }
        }
    }
    false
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
