use std::collections::HashSet;

use super::super::evidence_fields::FieldNode;
use super::*;

type Selection = DiagnosticSelection;

fn fork(child: Selection) -> Selection {
    Selection::Payloads(Arc::new(DiagnosticPayloads {
        owner: "Fork".into(),
        tag: "Fork".into(),
        selections: [child.clone(), child]
            .into_iter()
            .enumerate()
            .map(|(index, selection)| {
                (
                    index,
                    DiagnosticPayload {
                        parameter: 0,
                        selection,
                    },
                )
            })
            .collect(),
        independently_typed: OnceLock::new(),
    }))
}

fn chain(depth: usize, leaf: Type) -> Selection {
    (0..depth).fold(Selection::from_written(&leaf), |child, _| fork(child))
}

fn count_retained(roots: &[&Selection]) -> usize {
    fn count(selection: &Selection, seen: &mut HashSet<SelectionKey>) {
        if seen.insert(selection.key())
            && let Selection::Payloads(payloads) = selection
        {
            for payload in payloads.selections.values() {
                count(&payload.selection, seen);
            }
        }
    }
    let mut seen = HashSet::new();
    for selection in roots {
        count(selection, &mut seen);
    }
    seen.len()
}

fn take_visits() -> usize {
    VISITS.with(|visits| visits.replace(0))
}

#[derive(Clone, Copy, Debug)]
enum Join {
    None,
    Shared,
    Distinct,
    Conflicting,
}

#[test]
fn agreement_and_recovery_projection_bound_work_by_unique_selection_paths() {
    let empty = veln_syntax::parse(&veln_source::SourceFile::new("main.veln", ""));
    let adts = AdtRegistry::from_module(&veln_ast::lower_surface_ast(&empty.tree));
    for depth in [12, 24, 48] {
        for join in [Join::None, Join::Shared, Join::Distinct, Join::Conflicting] {
            let left = chain(depth, Type::int());
            let right = chain(
                depth,
                if matches!(join, Join::Conflicting) {
                    Type::bool()
                } else {
                    Type::int()
                },
            );
            take_visits();
            let selected = match join {
                Join::None => left.clone(),
                Join::Shared => left.agree(&left),
                Join::Distinct | Join::Conflicting => left.agree(&right),
            };
            let comparisons = take_visits();
            let (projected, projections, witnesses) =
                project_and_check_witness(&selected, &adts, join, depth);

            let retained = count_retained(&[&left, &right, &selected, &projected]);
            eprintln!(
                "{join:?} at {depth}: {comparisons} comparisons, {projections} projections, {witnesses} witness visits, {retained} retained"
            );
            match join {
                Join::None | Join::Shared => assert_eq!(comparisons, 0),
                Join::Distinct | Join::Conflicting => {
                    assert!((depth..=depth + 1).contains(&comparisons))
                }
            }
            assert!((depth..=depth + 1).contains(&projections));
            assert!((depth..=depth + 1).contains(&witnesses));
            assert!(retained <= 4 * (depth + 1));
        }
    }
}

fn project_and_check_witness(
    selected: &Selection,
    adts: &AdtRegistry,
    join: Join,
    depth: usize,
) -> (Selection, usize, usize) {
    let missing = (0..depth).fold(ResultRecovery::whole(true), |child, _| {
        ResultRecovery::record(vec![(nominal_argument("Fork", 0), child)])
    });
    let projected = selected
        .for_branch_paths(&missing, &IntBranchEvidence::default())
        .unwrap();
    let projections = take_visits();
    let typed = !matches!(join, Join::Conflicting);
    assert_eq!(
        projected.independently_typed(adts),
        typed,
        "{join:?} at {depth}"
    );
    let witnesses = take_visits();
    assert_eq!(projected.independently_typed(adts), typed);
    assert_eq!(
        take_visits(),
        0,
        "the second read can use the cached result"
    );
    (projected, projections, witnesses)
}

#[test]
fn disjoint_callable_fields_reuse_persistent_prefixes() {
    let callable = Type::Function {
        params: Vec::new().into(),
        variadic: None,
        return_type: Box::new(Type::int()),
        effects: Vec::new(),
    };
    for (row, shared_scalar) in [("disjoint", false), ("shared scalar", true)] {
        for width in [128usize, 256, 512] {
            let labels = (0..width)
                .map(|index| format!("f{index}"))
                .collect::<Vec<_>>();
            let (prefixes, work) = collect_callable_prefixes(&labels, &callable, shared_scalar);
            let context = format!("{row}, {width} callable fields");
            let retained = check_callable_prefixes(&prefixes, &labels, shared_scalar, &context);
            eprintln!("{context}: {work} map steps, {retained} retained");
            let budget = 4 * width * (width.ilog2() as usize + 1);
            let work_budget = if shared_scalar { 2 * budget } else { budget };
            assert!(
                work <= work_budget,
                "{context}: {work} map steps exceeds {work_budget}"
            );
            assert!(
                retained <= budget,
                "{context}: {retained} retained exceeds {budget}"
            );

            if shared_scalar {
                check_unshared_scalar_agreement(prefixes.last().unwrap(), &callable, &context);
            }
        }
    }
}

fn collect_callable_prefixes(
    labels: &[String],
    callable: &Type,
    shared_scalar: bool,
) -> (Vec<Selection>, usize) {
    type Fields = EvidenceFields<Selection>;
    let arms = labels.iter().map(|name| {
        let mut fields = vec![(name.clone(), callable.clone())];
        if shared_scalar {
            fields.push(("n".into(), Type::int()));
        }
        Selection::from_written(&Type::Record(fields))
    });
    Fields::take_update_work();
    Fields::take_selection_work();
    let mut prefixes = Vec::<Selection>::new();
    for arm in arms {
        prefixes.push(
            prefixes
                .last()
                .map_or_else(|| arm.clone(), |last| last.agree(&arm)),
        );
    }
    let work = Fields::take_update_work() + Fields::take_selection_work();
    (prefixes, work)
}

fn check_callable_prefixes(
    prefixes: &[Selection],
    labels: &[String],
    shared_scalar: bool,
    context: &str,
) -> usize {
    let mut retained = HashSet::<*const FieldNode<Selection>>::new();
    for (index, prefix) in prefixes.iter().enumerate().skip(1) {
        let Selection::Fields(fields) = prefix else {
            panic!("{context}: expected fields at prefix {index}")
        };
        fields
            .entries
            .collect_field_nodes(&mut retained, &mut |_, _| {});
        for name in [&labels[0], &labels[index]] {
            let result = prefix.field(name).and_then(Selection::call_result);
            assert_eq!(
                result.as_ref().and_then(Selection::written_type),
                Some(&Type::int()),
                "{context}: callable {name} at prefix {index}"
            );
        }
        if let Some(next) = labels.get(index + 1) {
            assert!(
                prefix.field(next).is_none(),
                "{context}: early field {next}"
            );
        }
        assert_eq!(
            prefix.field("n").and_then(Selection::written_type),
            shared_scalar.then(Type::int).as_ref(),
            "{context}: scalar at prefix {index}"
        );
    }
    retained.len()
}

fn check_unshared_scalar_agreement(mixed: &Selection, callable: &Type, context: &str) {
    let without_n = Selection::from_written(&Type::Record(vec![(
        "only_callable".into(),
        callable.clone(),
    )]));
    let conflicting_n = Selection::from_written(&Type::Record(vec![("n".into(), Type::bool())]));
    let conflict = mixed.agree(&conflicting_n);
    for (side, joined, sticky) in [
        ("left", mixed.agree(&without_n), conflict.agree(&without_n)),
        ("right", without_n.agree(mixed), without_n.agree(&conflict)),
    ] {
        assert!(
            joined.field("n").is_none(),
            "{context}: unshared {side} scalar"
        );
        assert!(
            matches!(sticky.field("n"), Some(Selection::Conflict)),
            "{context}: unshared {side} conflict"
        );
    }
}
