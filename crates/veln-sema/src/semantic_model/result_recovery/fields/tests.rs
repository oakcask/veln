use super::{FieldNode, RecoveryFields};
use crate::semantic_model::{ResultRecovery, ValueRefusal};
use std::collections::HashSet;
use std::sync::Arc;

#[test]
fn retained_versions_share_the_unchanged_paths() {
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

    let count = 128usize;
    let labels = (0..count)
        // Alternate ends of the range so inserts do not all take one rotation.
        .map(|i| {
            let index = if i % 2 == 0 { i / 2 } else { count - 1 - i / 2 };
            format!("f_{index:03}")
        })
        .collect::<Vec<_>>();
    let mut versions = vec![RecoveryFields::default()];
    for label in &labels {
        let mut next = versions.last().unwrap().clone();
        next.union_assign(&RecoveryFields::new(vec![(
            label.clone(),
            ResultRecovery::whole(ValueRefusal::ZeroDivisor),
        )]));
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
