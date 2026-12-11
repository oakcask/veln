use super::*;

// Depth, not statement count: one record field needs a sibling's bound while
// the other recursively queries a block tail. A no-retry probe must not reopen
// that subtree's retry budget. Dependent local completion remains enabled.
#[test]
fn generic_local_scheme_aliases_nested_queries_have_bounded_work() {
    for (alias, initializer) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut measurements = Vec::new();
        for depth in if initializer {
            [4, 6, 8, 10]
        } else {
            [6, 8, 10, 12]
        } {
            let source = nested_workload(depth, alias, initializer);
            let started = std::time::Instant::now();
            let parsed = parse(&source);
            let parse_time = started.elapsed();
            assert!(parsed.diagnostics.is_empty());
            let started = std::time::Instant::now();
            let module = lower_surface_ast(&parsed.tree);
            let lower_time = started.elapsed();
            crate::call_resolution::generic::inference_work::take();
            let started = std::time::Instant::now();
            let diagnostics = analyze_surface_module(&module);
            let analyze_time = started.elapsed();
            let work = crate::call_resolution::generic::inference_work::take();
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            eprintln!(
                "nested alias={alias} initializer={initializer} depth={depth} bytes={}: parse={parse_time:?} lower={lower_time:?} analyze={analyze_time:?} queries={}",
                source.text().len(),
                work.instance_queries
            );
            measurements.push(work.instance_queries);
        }
        // Count queries, not elapsed time. Reopening the budget grows at least
        // fourfold per two levels. The smaller initializer depths permit a
        // larger ratio for polynomial work, but keep an absolute work bound.
        let (numerator, denominator) = if initializer { (3, 1) } else { (5, 2) };
        for pair in measurements.windows(2) {
            assert!(
                pair[1] * denominator <= pair[0] * numerator,
                "alias={alias} initializer={initializer}: {measurements:?}"
            );
        }
        assert!(
            measurements[3] < if initializer { 12_000 } else { 10_000 },
            "alias={alias} initializer={initializer}: {measurements:?}"
        );
    }
}

fn nested_workload(depth: usize, alias: bool, initializer: bool) -> SourceFile {
    let mut expr = "[42]".to_string();
    for index in 0..depth {
        let (binding, name) = if alias {
            (
                format!(" let local{index} = identity\n"),
                format!("local{index}"),
            )
        } else {
            (String::new(), "identity".to_string())
        };
        let body = if initializer {
            format!("let result{index} = {name}({expr})\n result{index}")
        } else {
            format!("{name}({expr})")
        };
        expr = format!("step({{items: begin\n{binding} {body}\n end, marker: empty()}}, hint()?)");
    }
    SourceFile::new(
        "main.veln",
        format!(
            "{IDENTITY}fn empty<T>() -> Vec<T>\n []\nend\nfn step<T, U>(value: {{items: Vec<T>, marker: Vec<U>}}, hint: U) -> Vec<T>\n value.items\nend\nfn hint() -> Result<Int, String>\n Ok(1)\nend\nfn check() -> Result<(), String>\n let x = {expr}\n Ok(())\nend\n"
        ),
    )
}

// A later initializer completes pendingN in one sibling while an independent
// sibling contains the recursive workload. Completion must not reopen retries
// throughout that independent subtree. Annotated controls isolate this path.
#[test]
fn generic_local_scheme_aliases_dependent_direct_queries_have_bounded_work() {
    dependent_initializer_queries(false, false, None);
}

#[test]
fn generic_local_scheme_aliases_dependent_alias_queries_have_bounded_work() {
    dependent_initializer_queries(true, false, None);
}

#[test]
fn generic_local_scheme_aliases_annotated_direct_queries_have_bounded_work() {
    dependent_initializer_queries(false, true, None);
}

#[test]
fn generic_local_scheme_aliases_annotated_alias_queries_have_bounded_work() {
    dependent_initializer_queries(true, true, None);
}

// A reference and an independent subtree coexist in the *same* argument.
// Neither discarding a wildcard read nor completing a named binding from that
// read may reopen retries in the independent recursive expression. The named
// binding is annotated so it does not itself escape with an incomplete type.
// Each named case owns a complete adjacent-depth series. Independent read
// forms do not need to share a test process or a failure report.
macro_rules! mixed_work_test {
    ($name:ident, $alias:expr, $annotated:expr, $read:expr) => {
        #[test]
        fn $name() {
            dependent_initializer_queries($alias, $annotated, Some($read));
        }
    };
}
mixed_work_test!(
    generic_local_scheme_aliases_mixed_direct_queries_have_bounded_work,
    false,
    false,
    "saved"
);
mixed_work_test!(
    mixed_direct_discarded_queries_have_bounded_work,
    false,
    false,
    "_"
);
mixed_work_test!(
    generic_local_scheme_aliases_mixed_alias_queries_have_bounded_work,
    true,
    false,
    "saved"
);
mixed_work_test!(
    mixed_alias_discarded_queries_have_bounded_work,
    true,
    false,
    "_"
);
mixed_work_test!(
    generic_local_scheme_aliases_mixed_annotated_direct_queries_have_bounded_work,
    false,
    true,
    "saved"
);
mixed_work_test!(
    mixed_annotated_direct_discarded_queries_have_bounded_work,
    false,
    true,
    "_"
);
mixed_work_test!(
    generic_local_scheme_aliases_mixed_annotated_alias_queries_have_bounded_work,
    true,
    true,
    "saved"
);
mixed_work_test!(
    mixed_annotated_alias_discarded_queries_have_bounded_work,
    true,
    true,
    "_"
);

fn dependent_initializer_queries(alias: bool, annotated: bool, read: Option<&str>) {
    let mut measurements = Vec::new();
    for depth in [4, 5, 6, 7, 8] {
        let source = dependent_initializer_workload(depth, alias, annotated, read, false);
        let started = std::time::Instant::now();
        let parsed = parse(&source);
        let parse_time = started.elapsed();
        assert!(parsed.diagnostics.is_empty());
        let started = std::time::Instant::now();
        let module = lower_surface_ast(&parsed.tree);
        let lower_time = started.elapsed();
        crate::call_resolution::generic::inference_work::take();
        let started = std::time::Instant::now();
        let diagnostics = analyze_surface_module(&module);
        let analyze_time = started.elapsed();
        let work = crate::call_resolution::generic::inference_work::take();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        eprintln!(
            "dependent alias={alias} annotated={annotated} read={read:?} depth={depth} bytes={}: parse={parse_time:?} lower={lower_time:?} analyze={analyze_time:?} queries={}",
            source.text().len(),
            work.instance_queries
        );
        if let Some(previous) = measurements.last() {
            assert!(
                work.instance_queries * 2 <= previous * 5,
                "alias={alias} annotated={annotated} read={read:?}: {measurements:?}, next={}",
                work.instance_queries
            );
        }
        measurements.push(work.instance_queries);
    }
    // The regression multiplies work by about three at every level. Count the
    // same instance-query entrypoint as the tail/initializer guard above, not
    // wall time. The adjacent ratios allow polynomial growth; the absolute
    // bound also rejects a merely reduced exponential multiplier. Mixed reads
    // use the original workload's budget: adding an unrelated pending-local
    // reference must not multiply queries of the recursive expression.
    assert!(
        measurements[4] < 14_000,
        "alias={alias} annotated={annotated} read={read:?}: {measurements:?}"
    );
}

fn dependent_initializer_workload(
    depth: usize,
    alias: bool,
    annotated: bool,
    read: Option<&str>,
    leaf_reads: bool,
) -> SourceFile {
    let mut expr = if leaf_reads {
        let reads = (0..depth)
            .map(|index| format!(" let _ = pending{index}\n"))
            .collect::<String>();
        format!("begin\n{reads} [42]\n end")
    } else {
        "[42]".to_string()
    };
    for index in 0..depth {
        let (binding, name) = if alias {
            (format!(" let id{index} = identity\n"), format!("id{index}"))
        } else {
            (String::new(), "identity".to_string())
        };
        let annotation = if annotated { ": Vec<Int>" } else { "" };
        let read_name = read.map(|read| {
            if read == "_" {
                read.to_string()
            } else {
                format!("{read}{index}: Vec<Int>")
            }
        });
        let left = match read_name {
            Some(read) => format!("begin\n let {read} = pending{index}\n {name}({expr})\n end"),
            None => format!("{name}({expr})"),
        };
        expr = format!(
            "step({{items: begin\n{binding} let pending{index}{annotation} = []\n let local{index} = first({left}, begin\n let fixed{index}: Vec<Int> = pending{index}\n [42]\n end)\n local{index}\n end, marker: empty()}}, hint()?)"
        );
    }
    SourceFile::new(
        "main.veln",
        format!(
            "{IDENTITY}fn empty<T>() -> Vec<T>\n []\nend\nfn first<T>(left: T, right: T) -> T\n left\nend\nfn step<T, U>(value: {{items: Vec<T>, marker: Vec<U>}}, hint: U) -> Vec<T>\n value.items\nend\nfn hint() -> Result<Int, String>\n Ok(1)\nend\nfn check() -> Result<(), String>\n let x = {expr}\n Ok(())\nend\n"
        ),
    )
}

// Unlike the mixed-read workload, these captures occur inside the recursive
// subtree itself. Compare pending locals with pre-annotated controls at every
// adjacent depth; a ratio alone would allow the regression's near doubling.
#[test]
fn generic_local_scheme_aliases_leaf_capture_queries_have_bounded_work() {
    compare_leaf_capture_queries(false);
}

#[test]
fn aliased_leaf_capture_queries_have_bounded_work() {
    compare_leaf_capture_queries(true);
}

fn compare_leaf_capture_queries(alias: bool) {
    let pending = leaf_capture_queries(alias, false);
    let controls = leaf_capture_queries(alias, true);
    for (pending, control) in pending.into_iter().zip(controls) {
        assert!(
            pending <= control * 2,
            "alias={alias}: pending={pending} control={control}"
        );
    }
}

// Own measurement and per-series budgets separately from pending/control comparison.
fn leaf_capture_queries(alias: bool, annotated: bool) -> Vec<usize> {
    let mut measurements = Vec::new();
    for depth in 4..=8 {
        let source = dependent_initializer_workload(depth, alias, annotated, Some("_"), true);
        let started = std::time::Instant::now();
        let parsed = parse(&source);
        let parse_time = started.elapsed();
        assert!(parsed.diagnostics.is_empty());
        let started = std::time::Instant::now();
        let module = lower_surface_ast(&parsed.tree);
        let lower_time = started.elapsed();
        crate::call_resolution::generic::inference_work::take();
        let started = std::time::Instant::now();
        let diagnostics = analyze_surface_module(&module);
        let analyze_time = started.elapsed();
        let work = crate::call_resolution::generic::inference_work::take();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        eprintln!(
            "leaf alias={alias} annotated={annotated} depth={depth} bytes={}: parse={parse_time:?} lower={lower_time:?} analyze={analyze_time:?} queries={}",
            source.text().len(),
            work.instance_queries
        );
        measurements.push(work.instance_queries);
    }
    for pair in measurements.windows(2) {
        assert!(pair[1] * 2 <= pair[0] * 5, "{measurements:?}");
    }
    // A shared 6,000-query ceiling leaves headroom for both pending
    // locals and annotated controls, but rejects the old 24,654 /
    // 24,534 amplification even though it passed the ratio check.
    assert!(
        measurements[4] < 6_000,
        "alias={alias} annotated={annotated}: {measurements:?}"
    );
    measurements
}
