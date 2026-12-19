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
