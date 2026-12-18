use super::{RecoveryNode, ResultRecovery, ValueRefusal, fields::RecoveryFields};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock, Weak};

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
fn has_joined_divisor(left: &ResultRecovery, right: &ResultRecovery) -> bool {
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
        if left.is_whole() || right.is_whole() {
            return true;
        }
        extend_shared_paths(&mut work, a, b, &left, &right);
    }
    false
}

// Visit matching labels only. A deferred union contributes both of its
// operands at the current path without forcing a field selection.
fn extend_shared_paths(
    work: &mut Vec<(ResultRecovery, ResultRecovery)>,
    a: &RecoveryNode,
    b: &RecoveryNode,
    left: &ResultRecovery,
    right: &ResultRecovery,
) {
    match (a, b) {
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
        _ => unreachable!("whole refusals are handled before descent"),
    }
}

/// A pointwise union, possibly followed by a divisor-only projection. Its
/// children are not materialized until a caller requests a particular label.
#[derive(Debug)]
pub(super) struct DeferredJoin {
    pub(super) inputs: [ResultRecovery; 2],
    pub(super) refusal: ValueRefusal,
    pub(super) has_divisor: bool,
    pub(super) only_divisors: bool,
    divisors_only: bool,
    pub(super) divisors: OnceLock<ResultRecovery>,
    selections: Mutex<Selections>,
}

#[derive(Debug, Default)]
struct Selections {
    fields: HashMap<Arc<str>, ResultRecovery>,
    // Distinct labels can reach the same pair of children. Share those
    // resulting roots without owning any additional recovery values.
    joins: RecoveryJoins,
}

impl DeferredJoin {
    fn new_root(
        left: &ResultRecovery,
        right: &ResultRecovery,
        divisors_only: bool,
    ) -> Arc<RecoveryNode> {
        Self::with_summary(
            [left.clone(), right.clone()],
            left.refusal() | right.refusal(),
            has_joined_divisor(left, right),
            left.is_divisor_only() && right.is_divisor_only(),
            divisors_only,
        )
    }

    fn with_summary(
        inputs: [ResultRecovery; 2],
        refusal: ValueRefusal,
        has_divisor: bool,
        only_divisors: bool,
        divisors_only: bool,
    ) -> Arc<RecoveryNode> {
        count_deferred_work();
        Arc::new(RecoveryNode::Deferred(Self {
            inputs,
            refusal,
            has_divisor,
            only_divisors: divisors_only || only_divisors,
            divisors_only,
            divisors: OnceLock::new(),
            selections: Mutex::default(),
        }))
    }

    pub(super) fn project(&self) -> ResultRecovery {
        // The projection owns the original operands, not the join that
        // caches it. It applies filtering after combining selected paths.
        ResultRecovery(Some(Self::with_summary(
            self.inputs.clone(),
            self.refusal,
            self.has_divisor,
            true,
            true,
        )))
    }

    pub(super) fn field(&self, name: &str) -> ResultRecovery {
        if let Some(result) = self.cached_field(name) {
            return result;
        }
        enum Work<'a> {
            Visit(&'a ResultRecovery),
            Finish(&'a DeferredJoin),
        }
        let mut pending = vec![Work::Finish(self)];
        pending.extend(self.inputs.iter().rev().map(Work::Visit));
        let mut facts = Vec::new();
        let name: Arc<str> = Arc::from(name);
        while let Some(step) = pending.pop() {
            match step {
                Work::Visit(fact) => {
                    if let Some(RecoveryNode::Deferred(join)) = fact.0.as_deref() {
                        if let Some(result) = join.cached_field(&name) {
                            facts.push(result);
                        } else {
                            pending.push(Work::Finish(join));
                            pending.extend(join.inputs.iter().rev().map(Work::Visit));
                        }
                    } else {
                        facts.push(fact.field(&name));
                    }
                }
                Work::Finish(join) => {
                    let right = facts.pop().expect("right selected field");
                    let left = facts.pop().expect("left selected field");
                    facts.push(join.remember_field(&name, &left, &right));
                }
            }
        }
        facts.pop().expect("selected field of deferred join")
    }

    fn cached_field(&self, name: &str) -> Option<ResultRecovery> {
        self.selections.lock().unwrap().fields.get(name).cloned()
    }

    fn remember_field(
        &self,
        name: &Arc<str>,
        left: &ResultRecovery,
        right: &ResultRecovery,
    ) -> ResultRecovery {
        let mut selections = self.selections.lock().unwrap();
        if let Some(result) = selections.fields.get(name.as_ref()) {
            return result.clone();
        }
        count_deferred_work();
        let result = selections.joins.defer(left, right, self.divisors_only);
        selections.fields.insert(name.clone(), result.clone());
        result
    }

    pub(super) fn release(self, work: &mut Vec<Arc<RecoveryNode>>) {
        count_deferred_work();
        for mut input in self.inputs {
            work.extend(input.0.take());
        }
        for mut field in self.selections.into_inner().unwrap().fields.into_values() {
            work.extend(field.0.take());
        }
        if let Some(mut projected) = self.divisors.into_inner() {
            work.extend(projected.0.take());
        }
    }

    #[cfg(test)]
    pub(super) fn collect_nodes(&self, seen: &mut std::collections::HashSet<*const ()>) {
        for input in &self.inputs {
            input.collect_nodes(seen);
        }
        if let Some(projected) = self.divisors.get() {
            projected.collect_nodes(seen);
        }
        for field in self.selections.lock().unwrap().fields.values() {
            field.collect_nodes(seen);
        }
    }
}

#[cfg(test)]
thread_local! {
    static DEFERRED_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn take_deferred_work() -> usize {
    DEFERRED_WORK.with(|work| work.replace(0))
}

#[inline]
fn count_deferred_work() {
    #[cfg(test)]
    DEFERRED_WORK.with(|work| work.set(work.get() + 1));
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
