use super::fields::take_field_work;
use super::joins::take_deferred_work;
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

#[derive(Clone, Copy, Debug)]
enum SharedPaths {
    OmittedLeft,
    BinaryIndex,
}

impl SharedPaths {
    fn suffix(self, width: usize, arm: usize, mut root: ResultRecovery) -> ResultRecovery {
        let clean = ResultRecovery::default();
        match self {
            // GAP shape: a zero bit removes its arm, but the other arms
            // continue through whichever of their shared children is read.
            Self::OmittedLeft => {
                for bit in 0..width {
                    let left = if bit == arm { &clean } else { &root };
                    root = branch(left, &root);
                }
            }
            // A second arrangement discriminates arms by a compact binary
            // address instead of a one-hot suffix of shared payloads.
            Self::BinaryIndex => {
                for bit in 0..self.suffix_depth(width) {
                    root = if arm & (1 << bit) == 0 {
                        branch(&root, &clean)
                    } else {
                        branch(&clean, &root)
                    };
                }
            }
        }
        root
    }

    fn selected_suffix(self, arm: usize) -> usize {
        match self {
            Self::OmittedLeft => 1 << arm,
            Self::BinaryIndex => arm,
        }
    }

    fn suffix_depth(self, width: usize) -> usize {
        match self {
            Self::OmittedLeft => width,
            Self::BinaryIndex => width.next_power_of_two().ilog2() as usize,
        }
    }

    fn arms(self, width: usize) -> Vec<ResultRecovery> {
        let leaf = ResultRecovery::record(vec![
            (
                "bad".into(),
                ResultRecovery::whole(ValueRefusal::ZeroDivisor),
            ),
            (
                "ordinary".into(),
                ResultRecovery::whole(ValueRefusal::Recovery),
            ),
        ]);
        let clean = ResultRecovery::default();
        (0..width)
            .map(|arm| {
                let mut root = self.suffix(width, arm, leaf.clone());
                for bit in 0..width {
                    let left = if bit == arm { &clean } else { &root };
                    root = branch(left, &root);
                }
                root
            })
            .collect()
    }

    fn select(
        self,
        root: &ResultRecovery,
        width: usize,
        mask: usize,
        arm: usize,
    ) -> ResultRecovery {
        let mut selected = root.clone();
        for (path, len) in [
            (mask, width),
            (self.selected_suffix(arm), self.suffix_depth(width)),
        ] {
            for bit in (0..len).rev() {
                selected = selected.field(if path & (1 << bit) == 0 {
                    "left"
                } else {
                    "right"
                });
            }
        }
        selected
    }
}

fn branch(left: &ResultRecovery, right: &ResultRecovery) -> ResultRecovery {
    ResultRecovery::record(
        [("left", left), ("right", right)]
            .into_iter()
            .filter(|(_, fact)| fact.has_recovery())
            .map(|(label, fact)| (label.into(), fact.clone()))
            .collect(),
    )
}

fn progressively_join(arms: &[ResultRecovery]) -> Vec<ResultRecovery> {
    let mut bindings = vec![ResultRecovery::default()];
    let mut joins = RecoveryJoins::default();
    for arm in arms {
        bindings.push(joins.union(bindings.last().unwrap(), arm));
    }
    bindings
}

#[test]
fn distinct_path_joins_preserve_each_saved_selection() {
    let width = 5;
    for layout in [SharedPaths::OmittedLeft, SharedPaths::BinaryIndex] {
        let bindings = progressively_join(&layout.arms(width));
        for (live_arms, root) in bindings.iter().enumerate() {
            let projected = root.only_divisor_refusals();
            for mask in 0..1 << width {
                for arm in 0..width {
                    let enabled = arm < live_arms && mask & (1 << arm) != 0;
                    let case =
                        format!("{layout:?}, bindings={live_arms}, mask={mask:b}, arm={arm}");
                    let selected = layout.select(root, width, mask, arm);
                    let projected = layout.select(&projected, width, mask, arm);
                    let expected = if enabled {
                        ValueRefusal::ZeroDivisor
                    } else {
                        ValueRefusal::None
                    };
                    assert_eq!(selected.field("bad").refusal(), expected, "{case}");
                    assert_eq!(projected.field("bad").refusal(), expected, "{case}");
                    assert_eq!(
                        selected.field("ordinary").refusal(),
                        enabled.into(),
                        "{case}"
                    );
                    assert!(!projected.field("ordinary").has_recovery(), "{case}");
                    assert!(!selected.field("clean").has_recovery(), "{case}");
                    assert!(!projected.field("clean").has_recovery(), "{case}");
                }
            }
        }
    }
}

#[test]
fn distinct_path_joins_scale_with_input_graph_not_subsets() {
    for layout in [SharedPaths::OmittedLeft, SharedPaths::BinaryIndex] {
        let mut previous = None;
        for width in [10, 11, 18, 19] {
            let measurements = measure_distinct_path_joins(layout, width);
            if let Some((prior_width, prior)) = previous
                && width == prior_width + 1
            {
                for (actual, before) in measurements.into_iter().zip(prior) {
                    assert!(
                        actual <= 2 * before,
                        "{layout:?} width={width}: {measurements:?} grew from {prior:?}"
                    );
                }
            }
            previous = Some((width, measurements));
        }
    }
}

fn measure_distinct_path_joins(layout: SharedPaths, width: usize) -> [usize; 6] {
    let arms = layout.arms(width);
    let inputs = ResultRecovery::count_nodes(&arms);
    take_join_work();
    let bindings = progressively_join(&arms);
    let join_work = take_join_work();
    let root = bindings.last().unwrap();
    let projected = root.only_divisor_refusals();
    let projection_work = take_join_work();
    let live = || ResultRecovery::count_nodes(bindings.iter().chain([&projected]));
    let retained = live();
    let case = format!("{layout:?} width={width} inputs={inputs}");
    assert!(join_work <= 32 * width, "{case}: joins {join_work}");
    assert!(
        projection_work <= 32 * width,
        "{case}: projection {projection_work}"
    );
    assert!(
        retained <= inputs + 16 * width,
        "{case}: retained {retained}"
    );

    let selected = measure_distinct_path_selection(layout, width, &projected, &case);
    let retained_after_selection = live();
    assert!(
        selected <= 8 * inputs && retained_after_selection <= 4 * retained,
        "{case}: selected work={selected} retained={retained_after_selection}"
    );
    let roots = [root, &projected].map(weak_root);
    drop((arms, bindings, projected));
    let release_work = measure_distinct_path_release(roots, retained_after_selection, &case);
    let measurements = [
        join_work,
        projection_work,
        retained,
        selected,
        retained_after_selection,
        release_work,
    ];
    eprintln!(
        "{case}: join/projection/retained/selection/selected-retained/release = {measurements:?}"
    );
    measurements
}

fn measure_distinct_path_selection(
    layout: SharedPaths,
    width: usize,
    projected: &ResultRecovery,
    case: &str,
) -> usize {
    let newest = width - 1;
    let mask = (1 << newest) | 1;
    let probe = |arm| layout.select(projected, width, mask, arm).field("bad");
    assert_eq!(probe(newest).refusal(), ValueRefusal::ZeroDivisor, "{case}");
    assert!(!probe(newest - 1).has_recovery(), "{case}");
    let selected = take_join_work();
    assert!(probe(newest).is_whole(), "{case}");
    assert_eq!(
        take_deferred_work(),
        0,
        "{case}: repeat forced another join"
    );
    assert!(
        take_field_work() <= 2 * (width + layout.suffix_depth(width) + 1),
        "{case}: repeat did more than read the selected AVL paths"
    );
    selected
}

fn measure_distinct_path_release(
    roots: [Weak<RecoveryNode>; 2],
    retained: usize,
    case: &str,
) -> usize {
    let work = take_join_work();
    assert!(roots.iter().all(|root| root.upgrade().is_none()), "{case}");
    assert!(work <= retained, "{case}: release={work}");
    work
}

fn take_join_work() -> usize {
    take_field_work() + take_deferred_work()
}

#[test]
fn divisor_projection_does_not_distribute_over_deferred_whole_absorption() {
    let field = |name: &str, fact| ResultRecovery::record(vec![(name.into(), fact)]);
    let ordinary = ResultRecovery::whole(ValueRefusal::Recovery);
    let zero = ResultRecovery::whole(ValueRefusal::ZeroDivisor);
    let left = field("nested", field("shared", ordinary.clone()));
    let right = field("nested", field("shared", field("bad", zero.clone())));
    let joined = RecoveryJoins::default().union(&left, &right);
    let projected = joined.only_divisor_refusals();
    for root in [&joined, &projected] {
        let nested = root.field("nested");
        assert!(!nested.is_whole());
        assert!(!nested.field("independent").has_recovery());
        let shared = nested.field("shared");
        assert!(shared.is_whole());
        assert!(shared.field("bad").shares_root(&zero));
        assert!(shared.field("clean").shares_root(&zero));
    }
}

#[test]
fn duplicate_field_summary_only_projects_when_a_path_refuses() {
    let field = |name: &str, fact| ResultRecovery::record(vec![(name.into(), fact)]);
    let ordinary = ResultRecovery::whole(ValueRefusal::Recovery);
    let overwritten = ResultRecovery::record(vec![
        (
            "duplicate".into(),
            ResultRecovery::whole(ValueRefusal::ZeroDivisor),
        ),
        ("duplicate".into(), ordinary.clone()),
    ]);
    assert_eq!(overwritten.refusal(), ValueRefusal::ZeroDivisor);
    assert!(!overwritten.only_divisor_refusals().has_recovery());
    // The stale zero summary matters only if it joins an absorbing whole
    // refusal at the same prefix. A lazy parent must distinguish the two.
    let left = field("nested", field("candidate", overwritten));
    let mut joins = RecoveryJoins::default();
    for (label, expected) in [("candidate", true), ("sibling", false)] {
        let right = field("nested", field(label, ordinary.clone()));
        let projected = joins.union(&left, &right).only_divisor_refusals();
        assert_eq!(projected.has_recovery(), expected, "{label}");
        let candidate = projected.field("nested").field("candidate");
        assert_eq!(candidate.is_whole(), expected, "{label}");
        assert_eq!(
            candidate.field("anything").has_recovery(),
            expected,
            "{label}"
        );
    }
}

#[test]
fn deep_chain_of_deferred_fields_projects_selects_and_releases_on_small_stack() {
    on_small_stack(|| {
        let field = |name: &str, refusal| {
            ResultRecovery::record(vec![(name.into(), ResultRecovery::whole(refusal))])
        };
        let bad = field("bad", ValueRefusal::ZeroDivisor);
        let ordinary = field("ordinary", ValueRefusal::Recovery);
        let weak_bad = weak_root(&bad);
        let mut joins = RecoveryJoins::default();
        let mut chain = joins.defer(&bad, &ordinary, false);
        for _ in 0..16384 {
            joins.union_assign(&mut chain, &ordinary);
        }
        let projected = chain.only_divisor_refusals();
        let [weak_chain, weak_projected] = [&chain, &projected].map(weak_root);
        drop((bad, ordinary, chain));
        assert!(
            weak_chain.upgrade().is_none(),
            "projection must not own its source"
        );
        assert_eq!(projected.field("bad").refusal(), ValueRefusal::ZeroDivisor);
        assert!(!projected.field("ordinary").has_recovery());
        drop(projected);
        assert!(weak_bad.upgrade().is_none(), "release reaches the bottom");
        assert!(
            weak_projected.upgrade().is_none(),
            "cached paths do not retain their root"
        );
    });
}
