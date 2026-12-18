use super::{RecoveryJoins, RecoveryNode, ResultRecovery, ValueRefusal, joins::has_joined_divisor};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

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
    pub(super) fn new_root(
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
