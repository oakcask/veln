use super::*;
use std::collections::HashSet;

fn callable(returns: Type) -> Type {
    Type::Function {
        params: Vec::new().into(),
        variadic: None,
        return_type: Box::new(returns),
        effects: vec!["time".into()],
    }
}

fn singleton_field(name: &str, returns: Type) -> IntBranchEvidence {
    IntBranchEvidence::diagnostic_callable_paths(&Type::Record(vec![(
        name.into(),
        callable(returns),
    )]))
}

#[test]
fn branch_witness_union_joins_evidence_below_a_shared_field() {
    let arm = |name: &str| singleton_field("call", Type::Record(vec![(name.into(), Type::int())]));
    let left = arm("before");
    let right = arm("after");
    let mut joined = left.clone();
    joined.union(&right);

    let result = |arm: &IntBranchEvidence| arm.field("call").diagnostic_call_result();
    assert!(result(&joined).field("before").established);
    assert!(result(&joined).field("after").established);
    assert!(result(&left).field("after").is_empty());
    assert!(result(&right).field("before").is_empty());
}

fn measure_prefix_selection(
    prefixes: &[OperandEvidence],
    labels: &[String],
    distinct: bool,
) -> usize {
    WitnessFields::take_selection_work();
    for (index, prefix) in prefixes.iter().enumerate() {
        assert_eq!(
            prefix.extra.fields.len(),
            if distinct { index + 1 } else { 1 }
        );
        for name in [&labels[0], &labels[index]] {
            let selected = prefix.record_field(name).extra.diagnostic_call_result();
            assert!(selected.established, "prefix {index} lost field {name}");
        }
        assert!(prefix.record_field("absent").extra.is_empty());
    }
    WitnessFields::take_selection_work()
}

fn measure_prefix_work(width: usize, distinct: bool) -> [usize; 3] {
    let labels = (0..width)
        .map(|index| format!("f{}", if distinct { index } else { 0 }))
        .collect::<Vec<_>>();
    let arms = labels
        .iter()
        .map(|name| singleton_field(name, Type::int()))
        .collect::<Vec<_>>();
    WitnessFields::take_update_work();
    let mut joined = IntBranchEvidence::default();
    let prefixes = arms
        .into_iter()
        .map(|arm| {
            joined.union(&arm);
            // Unresolved joins save their extra evidence across lexical reads.
            joined.for_reported_type(&Type::Unknown)
        })
        .collect::<Vec<_>>();
    let update = WitnessFields::take_update_work();

    let select = measure_prefix_selection(&prefixes, &labels, distinct);

    // Count each reachable key/value node once, including nested paths,
    // while every saved prefix is still live. Counting roots would miss
    // the cost of copying a whole prefix's map into a new allocation.
    let mut nodes = HashSet::new();
    for prefix in &prefixes {
        prefix.extra.fields.collect_field_nodes(&mut nodes);
    }
    [update, select, nodes.len()]
}

#[test]
fn branch_witness_field_work_and_storage_scale_with_distinct_labels() {
    for distinct in [true, false] {
        let mut previous = None;
        for width in [128, 256, 512] {
            let [update, select, retained] = measure_prefix_work(width, distinct);
            let counts = [update, select, retained];
            eprintln!("distinct={distinct}, width={width}: update, select, retained = {counts:?}");
            let levels = width.ilog2() as usize + 1;
            let budgets = [4 * width * levels, 8 * width * levels, 4 * width * levels];
            for (count, budget) in counts.into_iter().zip(budgets) {
                assert!(
                    count > 0 && count <= budget,
                    "count {count} exceeds budget {budget}"
                );
            }
            if let Some(smaller) = previous {
                for (larger, smaller) in counts.into_iter().zip(smaller) {
                    assert!(
                        larger <= 3 * smaller,
                        "adjacent-size growth: {smaller} -> {larger}"
                    );
                }
            }
            previous = Some(counts);
        }
    }
}

fn measure_rejoin_work(width: usize) -> usize {
    let labels = (0..=2 * width)
        .map(|index| format!("f{index}"))
        .collect::<Vec<_>>();
    let mut prefixes = vec![singleton_field(&labels[0], Type::int())];
    let mut work = 0;
    for (index, names) in labels[1..].as_chunks::<2>().0.iter().enumerate() {
        let prefix = &prefixes[index];
        let mut left = prefix.clone();
        left.union(&singleton_field(&names[0], Type::int()));
        let mut right = prefix.clone();
        right.union(&singleton_field(&names[1], Type::int()));
        let mut joined = left.clone();
        WitnessFields::take_update_work();
        joined.union(&right);
        work += WitnessFields::take_update_work();

        assert_eq!(joined.fields.len(), 2 * index + 3, "rejoin {index}");
        for name in [&labels[0], &names[0], &names[1]] {
            assert!(
                joined.field(name).diagnostic_call_result().established,
                "rejoin {index} lost {name}"
            );
        }
        assert!(joined.field("absent").is_empty(), "rejoin {index}");
        for (arm, own, sibling) in [(&left, 0, 1), (&right, 1, 0)] {
            assert!(arm.field(&names[own]).diagnostic_call_result().established);
            assert!(arm.field(&names[sibling]).is_empty());
        }
        prefixes.push(joined);
    }
    check_retained_rejoin_prefixes(&prefixes, &labels);
    work
}

fn check_retained_rejoin_prefixes(prefixes: &[IntBranchEvidence], labels: &[String]) {
    let (final_prefix, older_prefixes) = prefixes.split_last().unwrap();
    // Keep every old prefix live through the last union and verify that later
    // fields did not leak into those versions.
    for (index, prefix) in older_prefixes.iter().enumerate() {
        assert_eq!(prefix.fields.len(), 2 * index + 1, "prefix {index}");
        assert!(prefix.field(&labels[2 * index + 1]).is_empty());
        assert!(prefix.field(&labels[2 * index + 2]).is_empty());
    }
    for label in labels {
        assert!(
            final_prefix
                .field(label)
                .diagnostic_call_result()
                .established,
            "final rejoin lost {label}"
        );
    }
}

#[test]
fn branch_witness_rejoin_skips_shared_prefix_fields() {
    let mut previous = None;
    for width in [128usize, 256, 512] {
        let work = measure_rejoin_work(width);
        eprintln!("rejoin width={width}: merge work = {work}");
        let levels = (2 * width + 1).ilog2() as usize + 1;
        let budget = 16 * width * levels;
        assert!(
            work > 0 && work <= budget,
            "width {width}: {work} > {budget}"
        );
        if let Some(smaller) = previous {
            assert!(
                work <= 3 * smaller,
                "adjacent-size growth: {smaller} -> {work}"
            );
        }
        previous = Some(work);
    }
}
