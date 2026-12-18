use super::fields::take_field_work;
use super::{RecoveryJoins, RecoveryNode, ResultRecovery, ValueRefusal};
use std::fmt::Write;
use std::sync::{Arc, Weak};
use std::time::Instant;
use veln_ast::lower_surface_ast;
use veln_source::SourceFile;
use veln_syntax::parse;

#[test]
fn chained_branch_refusal_work_is_subquadratic_with_live_bindings() {
    let small = 128usize;
    let large = 2 * small;
    let distinct_small = measure_field_join_work(small, true, false);
    let distinct_large = measure_field_join_work(large, true, false);
    let repeated_small = measure_field_join_work(small, false, false);
    let repeated_large = measure_field_join_work(large, false, false);
    // Each guard adds one field; same-label joins stay constant work and
    // distinct labels do at most a logarithmic path update per guard.
    // The first join has no inherited paths, so compare against the number
    // of joins that can perform an update to a previous version.
    assert!(
        repeated_large * (small - 1) <= repeated_small * (large - 1),
        "same label: {small} joins visited {repeated_small} fields, {large} joins visited {repeated_large}"
    );
    assert!(
        distinct_large < 3 * distinct_small
            && distinct_large <= repeated_large * (large.ilog2() as usize + 1),
        "distinct labels: {small} joins visited {distinct_small} fields, {large} joins visited {distinct_large}"
    );
}

#[test]
fn shared_branch_rejoin_work_is_subquadratic_with_live_bindings() {
    let (small, large) = (128, 256);
    for (case, distinct) in [("distinct", true), ("fixed", false)] {
        let small_work = measure_field_join_work(small, distinct, true);
        let large_work = measure_field_join_work(large, distinct, true);
        assert!(
            large_work < 3 * small_work,
            "{case} labels: {small} -> {large} rejoins, work {small_work} -> {large_work}"
        );
    }
}

fn measure_field_join_work(joins: usize, distinct: bool, rejoin: bool) -> usize {
    let source = branch_join_source(joins, distinct, rejoin);
    let case = format!("{joins} iterations, distinct labels: {distinct}, rejoin: {rejoin}");
    eprintln!("{case}");
    let start = Instant::now();
    let parsed = parse(&source);
    let parse_time = start.elapsed();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let start = Instant::now();
    let module = lower_surface_ast(&parsed.tree);
    let lower_time = start.elapsed();
    take_field_work();
    let start = Instant::now();
    let diagnostics = crate::analyze_surface_module(&module);
    let analyze_time = start.elapsed();
    let field_work = take_field_work();
    eprintln!(
        "{case}: parse={parse_time:?} lower={lower_time:?} analyze={analyze_time:?} field work={field_work}"
    );
    let expected = if rejoin { 2 * joins } else { joins };
    assert_eq!(diagnostics.len(), expected, "{diagnostics:#?}");
    assert!(
        diagnostics.iter().all(|d| d.id == "type.remainder_by_zero"),
        "{diagnostics:#?}"
    );
    assert!(field_work > joins, "the input did not exercise field joins");
    field_work
}

fn branch_join_source(joins: usize, distinct: bool, rejoin: bool) -> SourceFile {
    let mut text = String::from("fn producer(flag: Bool, x: Int)\n  let r_0 = {clean: x}\n");
    for index in 0..joins {
        let field = if distinct { index } else { 0 };
        let next = index + 1;
        if rejoin {
            for (local, label) in [("a", "f"), ("b", "g")] {
                writeln!(
                    text,
                    "  let {local}_{index} = if flag\n    r_{index}\n  else\n    {{{label}_{field}: x % 0}}\n  end"
                )
                .unwrap();
            }
            writeln!(
                text,
                "  let r_{next} = if flag\n    a_{index}\n  else\n    b_{index}\n  end"
            )
            .unwrap();
        } else {
            writeln!(
                text,
                "  let r_{next} = if flag\n    r_{index}\n  else\n    {{f_{field}: x % 0}}\n  end",
            )
            .unwrap();
        }
    }
    writeln!(text, "  r_{joins}\nend").unwrap();
    SourceFile::new("main.veln", text)
}

#[test]
fn joins_preserve_selection_prerequisites_of_each_binding() {
    use crate::types::TypeEnvironment;

    let mut mismatches = Vec::new();
    for (case, selection, expected_effects) in [
        ("older path on old binding", "old.older", &[][..]),
        ("older path on new binding", "new.older", &[][..]),
        ("newer path on new binding", "new.newer", &[][..]),
        (
            "later refusal absent from old binding",
            "old.newer",
            &["net"][..],
        ),
        (
            "independent sibling on new binding",
            "new.clean",
            &["net"][..],
        ),
        ("inherited path after rejoin", "joined.older", &[][..]),
        ("left update after rejoin", "joined.newer", &[][..]),
        ("right update after rejoin", "joined.other", &[][..]),
        ("right update absent from left", "new.other", &["net"][..]),
        ("left update absent from right", "right.newer", &["net"][..]),
        (
            "independent sibling after rejoin",
            "joined.clean",
            &["net"][..],
        ),
    ] {
        eprintln!("{case}: {selection}");
        let text = format!(
            "fn keep(v: Int) -> Int effects [net]
  v
end
fn producer(flag: Bool, x: Int)
  let initial = {{clean: x, older: x, newer: x, other: x}}
  let old = if flag
    initial
  else
    {{older: x % 0}}
  end
  let new = if flag
    old
  else
    {{newer: x % 0}}
  end
  let right = if flag
    old
  else
    {{other: x % 0}}
  end
  let joined = if flag
    new
  else
    right
  end
  keep({selection})
end
"
        );
        let parsed = parse(&SourceFile::new("main.veln", text));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);
        let environment = TypeEnvironment::from_module(&module);
        let (diagnostics, _) =
            crate::pipeline::analyze_surface_module_with_facts_for_test(&module, &environment);
        let ids = diagnostics
            .iter()
            .map(|d| d.id.as_ref())
            .collect::<Vec<&str>>();
        let effects = &environment.function("producer").unwrap().effects;
        if ids != ["type.remainder_by_zero"; 3] || effects != expected_effects {
            mismatches.push(format!(
                "{case}: {selection} expected only three zero-remainder diagnostics and effects \
                 {expected_effects:?}, got {ids:?} and {effects:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn divisor_projection_shares_mixed_children_without_owning_inputs() {
    let depth = 14;
    let (root, pure) = shared_mixed_tree(depth);
    let projected = measure_projection(&root, depth);
    assert_projected_paths(&root, &projected, &pure, depth);
    assert_projection_lifetime(root, projected);
}

fn shared_mixed_tree(depth: usize) -> (ResultRecovery, ResultRecovery) {
    let zero = ResultRecovery::whole(ValueRefusal::ZeroDivisor);
    let pure = ResultRecovery::record(vec![("value".into(), zero.clone())]);
    let ordinary = ResultRecovery::whole(ValueRefusal::Recovery);
    let mixed = ResultRecovery::record(vec![
        ("zero".into(), pure.clone()),
        ("ordinary".into(), ordinary),
    ]);
    (nested_tree(depth, mixed), pure)
}

fn nested_tree(depth: usize, leaf: ResultRecovery) -> ResultRecovery {
    (0..depth).fold(leaf, |previous, _| {
        ResultRecovery::record(vec![
            ("left".into(), previous.clone()),
            ("right".into(), previous),
        ])
    })
}

fn measure_projection(root: &ResultRecovery, depth: usize) -> ResultRecovery {
    take_field_work();
    let projected = root.only_divisor_refusals();
    let visits = take_field_work();
    assert!(
        visits <= 6 * (depth + 1),
        "projection visited {visits} fields"
    );
    assert_eq!(
        ResultRecovery::count_nodes([&projected]),
        3 * depth + 5,
        "only one projected subtree per level, including the reused pure field"
    );
    assert!(root.only_divisor_refusals().shares_root(&projected));
    assert_eq!(take_field_work(), 0, "a live input reuses its projection");
    projected
}

fn assert_projected_paths(
    root: &ResultRecovery,
    projected: &ResultRecovery,
    pure: &ResultRecovery,
    depth: usize,
) {
    let mut original_leaf = root.clone();
    let mut projected_leaf = projected.clone();
    for _ in 0..depth {
        let left = projected_leaf.field("left");
        assert!(left.shares_root(&projected_leaf.field("right")));
        projected_leaf = left;
        original_leaf = original_leaf.field("left");
    }
    assert_eq!(
        original_leaf.field("ordinary").refusal(),
        ValueRefusal::Recovery
    );
    assert!(!projected_leaf.field("ordinary").has_recovery());
    assert!(projected_leaf.field("zero").shares_root(pure));
}

fn assert_projection_lifetime(root: ResultRecovery, projected: ResultRecovery) {
    let input = weak_root(&root);
    let output = weak_root(&projected);
    drop(projected);
    assert!(
        output.upgrade().is_some(),
        "the live input owns the projection"
    );
    let projected = root.only_divisor_refusals();
    drop(root);
    assert!(
        input.upgrade().is_none(),
        "the projection must not own its input"
    );
    drop(projected);
    assert!(
        output.upgrade().is_none(),
        "no cache owns the dead projection"
    );
}

fn weak_root(result: &ResultRecovery) -> Weak<RecoveryNode> {
    Arc::downgrade(result.0.as_ref().unwrap())
}

fn on_small_stack(test: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(test)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn cold_join_of_distinct_deep_roots_shares_matching_payloads() {
    on_small_stack(|| {
        let depth = 8192;
        let field = |name: &str, refusal| {
            ResultRecovery::record(vec![(name.into(), ResultRecovery::whole(refusal))])
        };
        let left = nested_tree(depth, field("bad_divisor", ValueRefusal::ZeroDivisor));
        let right = nested_tree(depth, field("other_error", ValueRefusal::Recovery));
        let mut joins = RecoveryJoins::default();
        let joined = joins.union(&left, &right);
        assert!(joined.shares_root(&joins.union(&right, &left)));
        let mut payload = joined.clone();
        for level in 0..depth {
            let child = payload.field("left");
            assert!(child.shares_root(&payload.field("right")), "level {level}");
            payload = child;
        }
        assert_eq!(
            payload.field("bad_divisor").refusal(),
            ValueRefusal::ZeroDivisor
        );
        assert_eq!(
            payload.field("other_error").refusal(),
            ValueRefusal::Recovery
        );
        assert!(!payload.field("clean").has_recovery());
        let roots = [&left, &right, &joined].map(weak_root);
        drop((left, right, joined));
        assert!(
            roots.iter().all(|root| root.upgrade().is_none()),
            "live cache must not own roots"
        );
        assert_eq!(
            payload.refusal(),
            ValueRefusal::ZeroDivisor,
            "independent owner keeps the leaf live"
        );
    });
}

#[test]
fn dropping_deep_mixed_root_releases_cached_projection_except_for_shared_subtree() {
    on_small_stack(|| {
        let depth = 16384;
        let (mixed, pure) = shared_mixed_tree(depth);
        let projection = mixed.only_divisor_refusals();
        assert!(mixed.only_divisor_refusals().shares_root(&projection));
        let shared = projection.field("right");
        let [mixed, projection, pure] = [mixed, projection, pure].map(|fact| weak_root(&fact));
        assert!(mixed.upgrade().is_none(), "last mixed owner was dropped");
        assert!(
            projection.upgrade().is_none(),
            "last projection owner was dropped"
        );
        assert!(
            pure.upgrade().is_some(),
            "independently owned projection preserves its descendant"
        );
        let weak_shared = weak_root(&shared);
        drop(shared);
        assert!(
            weak_shared.upgrade().is_none(),
            "last owner of the shared subtree was dropped"
        );
        assert!(
            pure.upgrade().is_none(),
            "release reached the bottom of the graph"
        );
    });
}
