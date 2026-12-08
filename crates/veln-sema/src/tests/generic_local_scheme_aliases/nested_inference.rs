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
