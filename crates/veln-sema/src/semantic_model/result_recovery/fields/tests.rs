use super::{FieldNode, RecoveryFields, take_field_work};
use crate::semantic_model::{RecoveryJoins, ResultRecovery, ValueRefusal};
use std::collections::HashSet;
use std::sync::Arc;

#[test]
fn retained_versions_share_the_unchanged_paths() {
    let count = 128usize;
    let labels = (0..count)
        // Alternate ends of the range so inserts do not all take one rotation.
        .map(|i| {
            let index = if i % 2 == 0 { i / 2 } else { count - 1 - i / 2 };
            format!("f_{index:03}")
        })
        .collect::<Vec<_>>();
    let mut versions = vec![RecoveryFields::default()];
    let mut joins = RecoveryJoins::default();
    for label in &labels {
        let mut next = versions.last().unwrap().clone();
        next.union_assign(
            &RecoveryFields::new(vec![(
                label.clone(),
                ResultRecovery::whole(ValueRefusal::ZeroDivisor),
            )]),
            &mut joins,
        );
        versions.push(next);
    }
    let mut seen = HashSet::new();
    for (prefix, version) in versions.iter().enumerate() {
        collect(version, &mut seen);
        for (index, label) in labels.iter().enumerate() {
            let expected = if index < prefix {
                ValueRefusal::ZeroDivisor
            } else {
                ValueRefusal::None
            };
            assert_eq!(version.get(label).refusal(), expected, "{prefix} {label}");
        }
        assert!(!version.get("clean").has_recovery());
    }
    // Keeping every version retains only the inserted fields, copied paths,
    // and rotation nodes, not the sum of the sizes of those versions.
    let limit = count * (count.ilog2() as usize + 4);
    assert!(
        seen.len() <= limit,
        "retained {} nodes, limit {limit}",
        seen.len()
    );
}

fn collect(tree: &RecoveryFields, seen: &mut HashSet<*const FieldNode>) {
    if let Some(node) = &tree.0
        && seen.insert(Arc::as_ptr(node))
    {
        let [left, right] = &node.children;
        assert!(left.height().abs_diff(right.height()) <= 1);
        collect(left, seen);
        collect(right, seen);
    }
}

#[test]
fn rejoining_shared_versions_keeps_field_work_and_storage_subquadratic() {
    // Start with a left-heavy subtree on each side. The first pair of
    // updates (a < b and g < h) rotates below the root in both branches.
    let (small, large) = (128, 256);
    let (small_work, small_nodes) = shared_rejoins(small);
    let (large_work, large_nodes) = shared_rejoins(large);
    eprintln!(
        "shared rejoins: {small} -> {large}, work {small_work} -> {large_work}, \
         retained nodes {small_nodes} -> {large_nodes}"
    );
    assert!(
        large_work < 3 * small_work && large_nodes < 3 * small_nodes,
        "shared rejoins: {small} -> {large}, work {small_work} -> {large_work}, \
         retained nodes {small_nodes} -> {large_nodes} (each must grow by < 3x)"
    );
}

fn shared_rejoins(count: usize) -> (usize, usize) {
    let refused = ResultRecovery::whole(ValueRefusal::ZeroDivisor);
    let mut joined = RecoveryFields::new(
        ["b", "d", "f", "h", "j"]
            .map(|label| (label.to_owned(), refused.clone()))
            .into(),
    );
    let mut live = vec![joined.clone()];
    take_field_work();
    let mut joins = RecoveryJoins::default();
    for i in 0..count {
        let (a, g) = (format!("a{i:04}"), format!("g{i:04}"));
        let mut left = joined.clone();
        let mut right = joined.clone();
        left.union_assign(&RecoveryFields::new(vec![(a, refused.clone())]), &mut joins);
        right.union_assign(&RecoveryFields::new(vec![(g, refused.clone())]), &mut joins);
        joined = left.clone();
        joined.union_assign(&right, &mut joins);
        live.extend([left, right, joined.clone()]);
    }
    let work = take_field_work();
    let mut seen = HashSet::new();
    for tree in &live {
        collect(tree, &mut seen);
    }
    assert_eq!(joined.len(), 5 + 2 * count);
    (work, seen.len())
}
