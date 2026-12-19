use super::*;
use crate::semantic_model::Type;

#[test]
fn private_function_may_omit_boundary_annotations_when_inference_is_complete() {
    let source = SourceFile::new("main.veln", "fn answer()\n  1\nend\n");
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);

    assert!(diagnostics.is_empty());
}

#[test]
fn unseeded_recursive_vector_returns_do_not_start_type_growth() {
    private_inference_counters::reset();
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn left()\n",
            "  begin\n",
            "    [right()]\n",
            "  end\n",
            "end\n",
            "\n",
            "fn right()\n",
            "  begin\n",
            "    [left()]\n",
            "  end\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);
    let counters = private_inference_counters::snapshot();

    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(diagnostics.iter().all(|diagnostic| {
        diagnostic.id == "type.private_inference_incomplete"
            && diagnostic.message.contains("return type")
    }));
    // Neither vector has an element independent of the cycle. No tentative
    // vector result is available to trigger another scan. An unchanged
    // call-site pass does not need a fresh body snapshot either.
    assert_eq!(counters.body_return_scans, 2, "{counters:#?}");
}

#[test]
fn reverse_order_divisor_return_replay_checks_each_body_a_bounded_number_of_times() {
    fn work(wrappers: usize) -> usize {
        // A declaration-order replay sees each caller before the callee that
        // invalidates its result. Keep this chain in reverse dependency order.
        let mut text = String::new();
        for index in (1..=wrappers).rev() {
            text.push_str(&format!(
                "fn wrap_{index}(x: Int)\n wrap_{}(x) + 1\nend\n",
                index - 1,
            ));
        }
        text.push_str("fn wrap_0(x: Int)\n x / 0\nend\n");
        let source = SourceFile::new("main.veln", text);
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);
        private_inference_counters::reset();
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.division_by_zero");
        private_inference_counters::snapshot().body_return_scans
    }

    let (small, large) = (work(32), work(64));
    assert!(
        small > 0 && large <= 2 * small,
        "32 wrappers: {small}; 64 wrappers: {large}"
    );
}

#[derive(Clone, Copy, Debug)]
enum RingDivisor {
    Nonzero,
    ZeroWithRecursiveDividend,
    ZeroWithKnownDividend,
}

fn deferred_return_ring(
    width: usize,
    divisor: RingDivisor,
    independent: Option<usize>,
) -> (
    TypeEnvironment,
    Vec<veln_diagnostics::Diagnostic>,
    private_inference_counters::Snapshot,
) {
    use std::fmt::Write as _;

    let mut source = String::new();
    for index in 0..width {
        let next = (index + 1) % width;
        let call = format!("f{next}(true)");
        let (dividend, divisor) = match (index, divisor) {
            (0, RingDivisor::ZeroWithRecursiveDividend) => (call.as_str(), 0),
            (0, RingDivisor::ZeroWithKnownDividend) => ("1", 0),
            _ => (call.as_str(), 1),
        };
        let tail = if Some(index) == independent {
            "2"
        } else {
            "alias"
        };
        writeln!(
            source,
            "fn f{index}(flag: Bool)
  let alias = begin
    let seed = if flag
      1
    else
      {call}
    end
    defer
      {dividend} / {divisor}
      ()
    end
    seed
  end
  {tail}
end"
        )
        .unwrap();
    }
    let parsed = parse(&SourceFile::new("main.veln", source));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    private_inference_counters::reset();
    let environment = TypeEnvironment::from_module(&module);
    let diagnostics =
        crate::pipeline::analyze_surface_module_with_environment_for_test(&module, &environment);
    (
        environment,
        diagnostics,
        private_inference_counters::snapshot(),
    )
}

#[test]
fn recursive_divisor_return_replay_bounds_body_and_dependency_work() {
    for width in [64, 128] {
        for (divisor, return_type) in [
            (RingDivisor::Nonzero, Type::int()),
            (RingDivisor::ZeroWithRecursiveDividend, Type::Unknown),
            (RingDivisor::ZeroWithKnownDividend, Type::Unknown),
        ] {
            let (environment, diagnostics, work) = deferred_return_ring(width, divisor, None);
            let label = format!("{width} functions, {divisor:?}");
            eprintln!(
                "{label}: {} body scans, {} reverse dependency edges",
                work.body_return_scans, work.body_return_dependent_edges
            );
            for index in 0..width {
                assert_eq!(
                    environment
                        .function(&format!("f{index}"))
                        .unwrap()
                        .return_type,
                    return_type,
                    "{label}: f{index}"
                );
            }
            match divisor {
                RingDivisor::Nonzero => {
                    assert!(diagnostics.is_empty(), "{label}: {diagnostics:#?}")
                }
                RingDivisor::ZeroWithKnownDividend => {
                    assert_eq!(diagnostics.len(), 1, "{label}: {diagnostics:#?}");
                    assert_eq!(diagnostics[0].id, "type.division_by_zero", "{label}");
                }
                // The final check does not know this dividend is Int. The
                // temporary candidate must not manufacture a divisor error.
                RingDivisor::ZeroWithRecursiveDividend => assert!(
                    diagnostics.iter().all(|d| d.id != "type.division_by_zero"),
                    "{label}: {diagnostics:#?}"
                ),
            }
            // Allow several passes over the sparse component. Count visits
            // as well as scans so work spent in a deduplicated queue counts.
            assert!(
                work.body_return_scans <= 6 * width + 8,
                "{label}: {work:#?}"
            );
            assert!(
                work.body_return_dependent_edges <= 8 * width + 8,
                "{label}: {work:#?}"
            );
        }
    }
}

#[test]
fn recursive_divisor_return_replay_preserves_an_independent_tail() {
    let (environment, diagnostics, _) =
        deferred_return_ring(3, RingDivisor::ZeroWithKnownDividend, Some(1));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.division_by_zero");
    for (name, ty) in [
        ("f0", Type::Unknown),
        ("f1", Type::int()),
        ("f2", Type::Unknown),
    ] {
        assert_eq!(
            environment.function(name).unwrap().return_type,
            ty,
            "{name}"
        );
    }
}

#[test]
fn reverse_order_admitted_returns_only_recheck_callers_of_settled_results() {
    fn work(wrappers: usize) -> private_inference_counters::Snapshot {
        let mut text = String::new();
        for index in (1..=wrappers).rev() {
            // The written result of fixed does not admit the call until the
            // omitted return of its argument is known.
            text.push_str(&format!(
                "fn wrap_{index}(x: Int)\n fixed(wrap_{}(x))\nend\n",
                index - 1,
            ));
        }
        text.push_str("fn wrap_0(x: Int)\n x / 1\nend\nfn fixed(x: Int) -> Int\n x\nend\n");
        let source = SourceFile::new("main.veln", text);
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);

        private_inference_counters::reset();
        let environment = TypeEnvironment::from_module(&module);
        let diagnostics = crate::pipeline::analyze_surface_module_with_environment_for_test(
            &module,
            &environment,
        );
        assert!(
            diagnostics.is_empty(),
            "{wrappers} wrappers: {diagnostics:#?}"
        );
        for index in 0..=wrappers {
            let name = format!("wrap_{index}");
            let signature = environment
                .function(&name)
                .unwrap_or_else(|| panic!("{name} missing"));
            assert_eq!(
                signature.return_type,
                crate::semantic_model::Type::int(),
                "{wrappers} wrappers: {name}"
            );
        }
        private_inference_counters::snapshot()
    }

    let (small, large) = (work(32), work(64));
    eprintln!(
        "admitted reverse chains (32/64 wrappers): body scans {}/{}, full snapshots {}/{}, signatures in full snapshots {}/{}",
        small.body_return_scans,
        large.body_return_scans,
        small.body_return_snapshots,
        large.body_return_snapshots,
        small.body_return_snapshot_signatures,
        large.body_return_snapshot_signatures,
    );
    assert!(
        small.body_return_scans >= 33 && large.body_return_scans <= 2 * small.body_return_scans,
        "body scans must grow at most linearly: 32 wrappers: {small:#?}; 64 wrappers: {large:#?}"
    );
    assert!(
        small.body_return_snapshots > 0
            && large.body_return_snapshots == small.body_return_snapshots
            && large.body_return_snapshot_signatures <= 2 * small.body_return_snapshot_signatures,
        "full signature rebuilds must not grow with depth: 32 wrappers: {small:#?}; 64 wrappers: {large:#?}"
    );
}
