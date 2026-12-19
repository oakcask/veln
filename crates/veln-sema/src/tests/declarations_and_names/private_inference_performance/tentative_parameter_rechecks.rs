use super::*;
use crate::semantic_model::Type;
use private_inference_counters::Snapshot;
use std::fmt::Write as _;

#[derive(Clone, Copy)]
enum Duplicate {
    None,
    First,
    Last,
}

fn lexical_dependency_source(
    size: usize,
    chain: bool,
    divide: bool,
    duplicate: Duplicate,
) -> SourceFile {
    let mut text = String::from(
        "fn f(flag: Bool)\n  let seed = if flag\n    1.0\n  else\n    f(true)\n  end\n  defer\n",
    );
    for i in 0..size {
        let argument = if chain && i > 0 {
            format!("a{}", i - 1)
        } else {
            "f(true)".to_owned()
        };
        writeln!(text, "    let a{i} = g{i}({argument})").unwrap();
    }
    match duplicate {
        Duplicate::First => text.push_str("    g0(f(true))\n"),
        Duplicate::Last => {
            for _ in 0..2 {
                writeln!(text, "    h(a{})", size - 1).unwrap();
            }
        }
        Duplicate::None => {}
    }
    if divide {
        writeln!(text, "    a{} / 0.0", size - 1).unwrap();
    }
    text.push_str("    ()\n  end\n  seed\nend\n");
    for i in 0..size {
        writeln!(text, "fn g{i}(n)\n  n\nend").unwrap();
    }
    if matches!(duplicate, Duplicate::Last) {
        text.push_str("fn h(x)\n  x\nend\n");
    }
    SourceFile::new("main.veln", text)
}

fn lexical_dependency_work(
    size: usize,
    chain: bool,
    divide: bool,
    duplicate: Duplicate,
) -> Snapshot {
    let parsed = parse(&lexical_dependency_source(size, chain, divide, duplicate));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    private_inference_counters::reset();
    let environment = TypeEnvironment::from_module(&module);
    let diagnostics =
        crate::pipeline::analyze_surface_module_with_environment_for_test(&module, &environment);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(
        environment.function("f").unwrap().return_type,
        Type::float()
    );
    for i in 0..size {
        let name = format!("g{i}");
        let signature = environment.function(&name).unwrap();
        assert_eq!(signature.params.as_slice(), &[Type::float()], "{name}");
        assert_eq!(signature.return_type, Type::float(), "{name}");
    }
    if matches!(duplicate, Duplicate::Last) {
        let signature = environment.function("h").unwrap();
        assert_eq!(signature.params.as_slice(), &[Type::float()], "h");
        assert_eq!(signature.return_type, Type::float(), "h");
    }
    private_inference_counters::snapshot()
}

fn check_doubled_work(name: &str, small: &Snapshot, large: &Snapshot, failures: &mut Vec<String>) {
    for (metric, a, b) in [
        (
            "body lines",
            small.body_return_lines,
            large.body_return_lines,
        ),
        (
            "body scans",
            small.body_return_scans,
            large.body_return_scans,
        ),
        (
            "reverse visits",
            small.body_return_dependent_edges,
            large.body_return_dependent_edges,
        ),
        (
            "body snapshot signatures",
            small.body_return_snapshot_signatures,
            large.body_return_snapshot_signatures,
        ),
        (
            "call-site snapshot signatures",
            small.call_site_snapshot_signatures,
            large.call_site_snapshot_signatures,
        ),
        (
            "call-site discovery",
            small.call_site_discovery_scans,
            large.call_site_discovery_scans,
        ),
        (
            "call-site lines",
            small.call_site_lines,
            large.call_site_lines,
        ),
        (
            "trial contributor index scans",
            small.trial_call_site_index_scans,
            large.trial_call_site_index_scans,
        ),
        (
            "trial schedule edges",
            small.trial_call_site_schedule_edges,
            large.trial_call_site_schedule_edges,
        ),
        (
            "signature lookups",
            small.signature_lookup_steps,
            large.signature_lookup_steps,
        ),
    ] {
        if b > 2 * a {
            failures.push(format!(
                "{name}: {metric}, expected at most {}, got {b} (80: {a})",
                2 * a
            ));
        }
    }
}

#[test]
fn tentative_parameter_rechecks_bound_work_across_lexical_dependencies() {
    let mut failures = Vec::new();
    for (name, chain, divide, duplicate) in [
        ("dependency chain", true, true, Duplicate::None),
        ("independent arguments", false, true, Duplicate::None),
        ("chain without division", true, false, Duplicate::None),
        (
            "duplicate first with division",
            true,
            true,
            Duplicate::First,
        ),
        (
            "duplicate first without division",
            true,
            false,
            Duplicate::First,
        ),
        ("duplicate last with division", true, true, Duplicate::Last),
        (
            "duplicate last without division",
            true,
            false,
            Duplicate::Last,
        ),
    ] {
        eprintln!("{name}: 80 and 160 parameters");
        let small = lexical_dependency_work(80, chain, divide, duplicate);
        let large = lexical_dependency_work(160, chain, divide, duplicate);
        check_doubled_work(name, &small, &large, &mut failures);
        eprintln!("{name}: {small:?} → {large:?}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
