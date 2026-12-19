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

#[derive(Clone, Copy, Debug, Default)]
enum Neighbor {
    #[default]
    None,
    Annotation,
    UnrelatedRefusal,
    ChainOutsideDefer,
    OuterReference,
    Alias,
    Begin,
    Wildcard,
    List,
    Field,
    ListField,
    ExplicitCall,
    Pipeline,
    Record,
    Match,
    WildcardRead,
    RecordRead,
    MatchRead,
}

fn lexical_dependency_source(
    size: usize,
    chain: bool,
    divide: bool,
    duplicate: Duplicate,
    neighbor: Neighbor,
) -> SourceFile {
    let mut text = String::from(
        "fn id<T>(x: T) -> T\n  x\nend\nfn f(flag: Bool)\n  let seed = if flag\n    1.0\n  else\n    f(true)\n  end\n",
    );
    let outside = matches!(neighbor, Neighbor::ChainOutsideDefer);
    if !outside {
        text.push_str("  defer\n");
    }
    for i in 0..size {
        let argument = if chain && i > 0 {
            format!("a{}", i - 1)
        } else {
            "f(true)".to_owned()
        };
        let indent = if outside { "  " } else { "    " };
        writeln!(text, "{indent}let a{i} = g{i}({argument})").unwrap();
    }
    write_chain_neighbor(&mut text, size, neighbor);
    write_duplicate_calls(&mut text, size, duplicate, neighbor);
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
    if matches!(neighbor, Neighbor::UnrelatedRefusal) {
        text.push_str("fn unrelated()\n  1 / 0\nend\n");
    }
    SourceFile::new("main.veln", text)
}

fn write_duplicate_calls(text: &mut String, size: usize, duplicate: Duplicate, neighbor: Neighbor) {
    match duplicate {
        Duplicate::First => text.push_str("    g0(f(true))\n"),
        Duplicate::Last => match neighbor {
            Neighbor::WildcardRead => {
                writeln!(
                    text,
                    "    let _ = h(a{})\n    let _ = h(a{})",
                    size - 1,
                    size - 1
                )
                .unwrap();
            }
            Neighbor::RecordRead | Neighbor::MatchRead => {
                text.push_str("    h(picked)\n    h(picked)\n")
            }
            _ => {
                for _ in 0..2 {
                    writeln!(text, "    h(a{})", size - 1).unwrap();
                }
            }
        },
        Duplicate::None => {}
    }
}

fn write_chain_neighbor(text: &mut String, size: usize, neighbor: Neighbor) {
    match neighbor {
        Neighbor::None | Neighbor::UnrelatedRefusal => {}
        Neighbor::Annotation => text.push_str("    let spare: Int = 1\n"),
        Neighbor::ChainOutsideDefer => text.push_str("  defer\n"),
        Neighbor::OuterReference => text.push_str("    seed\n"),
        Neighbor::Alias => writeln!(text, "    let spare = a{}", size - 1).unwrap(),
        Neighbor::Begin => text.push_str("    begin\n      ()\n    end\n"),
        Neighbor::Wildcard => text.push_str("    let _ = 1\n"),
        Neighbor::List => text.push_str("    let _ = [1, 2]\n"),
        Neighbor::Field => text.push_str("    let _ = {value: 1}.value\n"),
        Neighbor::ListField => text.push_str("    let _ = [{value: 1}.value, 2]\n"),
        Neighbor::ExplicitCall => text.push_str("    let _ = id<Int>(1)\n"),
        Neighbor::Pipeline => text.push_str("    let _ = 1 |> id()\n"),
        Neighbor::Record => text.push_str("    let {spare: unused} = {spare: 1}\n"),
        Neighbor::Match => {
            text.push_str("    match true\n      true => ()\n      false => ()\n    end\n")
        }
        Neighbor::WildcardRead => {} // The two h calls are the initializers.
        Neighbor::RecordRead => {
            writeln!(text, "    let {{flag: flag_value, data: {{value: picked, spare: _}}}} = {{flag: true, data: {{value: a{}, spare: 1}}}}", size - 1).unwrap();
            text.push_str("    let checked: Bool = flag_value\n");
        }
        Neighbor::MatchRead => {
            let last = size - 1;
            writeln!(text, "    let picked = match a{last} == 1.0\n      true => a{last}\n      false => 1.0\n    end").unwrap();
        }
    }
}

fn lexical_dependency_work(
    size: usize,
    chain: bool,
    divide: bool,
    duplicate: Duplicate,
    neighbor: Neighbor,
) -> Snapshot {
    let parsed = parse(&lexical_dependency_source(
        size, chain, divide, duplicate, neighbor,
    ));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    private_inference_counters::reset();
    let environment = TypeEnvironment::from_module(&module);
    let diagnostics =
        crate::pipeline::analyze_surface_module_with_environment_for_test(&module, &environment);
    if matches!(neighbor, Neighbor::UnrelatedRefusal) {
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id.as_str(), "type.division_by_zero");
    } else {
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    }
    let signature = environment.function("f").unwrap();
    assert_eq!(signature.params.as_slice(), &[Type::bool()], "f");
    assert_eq!(signature.return_type, Type::float(), "f");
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
        let small = lexical_dependency_work(80, chain, divide, duplicate, Neighbor::None);
        let large = lexical_dependency_work(160, chain, divide, duplicate, Neighbor::None);
        check_doubled_work(name, &small, &large, &mut failures);
        eprintln!("{name}: {small:?} → {large:?}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn tentative_parameter_rechecks_localize_work_with_neighboring_syntax_or_errors() {
    let mut failures = Vec::new();
    let measure = |neighbor| {
        (
            lexical_dependency_work(80, true, false, Duplicate::Last, neighbor),
            lexical_dependency_work(160, true, false, Duplicate::Last, neighbor),
        )
    };
    let baseline = measure(Neighbor::None);
    let wildcard = measure(Neighbor::Wildcard);
    check_doubled_work("None", &baseline.0, &baseline.1, &mut failures);
    eprintln!("None: {:?} → {:?}", baseline.0, baseline.1);
    for neighbor in [
        Neighbor::Annotation,
        Neighbor::UnrelatedRefusal,
        Neighbor::ChainOutsideDefer,
        Neighbor::OuterReference,
        Neighbor::Alias,
        Neighbor::Begin,
        Neighbor::Wildcard,
        Neighbor::List,
        Neighbor::Field,
        Neighbor::ListField,
        Neighbor::ExplicitCall,
        Neighbor::Pipeline,
        Neighbor::Record,
        Neighbor::Match,
        Neighbor::WildcardRead,
        Neighbor::RecordRead,
        Neighbor::MatchRead,
    ] {
        let name = format!("{neighbor:?}");
        let (small, large) = if matches!(neighbor, Neighbor::Wildcard) {
            wildcard
        } else {
            measure(neighbor)
        };
        check_doubled_work(&name, &small, &large, &mut failures);
        if matches!(
            neighbor,
            Neighbor::Wildcard
                | Neighbor::List
                | Neighbor::Field
                | Neighbor::ListField
                | Neighbor::ExplicitCall
                | Neighbor::Pipeline
        ) {
            for (size, control, one_line, added) in [
                (80, &baseline.0, &wildcard.0, &small),
                (160, &baseline.1, &wildcard.1, &large),
            ] {
                // The discarded initializer can add one line per scan of f, but
                // must not trigger another scan of the dependency chain.
                let max_lines = control.body_return_lines + control.body_return_scans;
                if added.body_return_scans != control.body_return_scans
                    || added.body_return_lines > max_lines
                    || added.body_return_lines != one_line.body_return_lines
                {
                    failures.push(format!(
                        "{name} at {size}: expected {} scans and {} lines (at most {max_lines}); got {} scans and {} lines",
                        control.body_return_scans, one_line.body_return_lines, added.body_return_scans, added.body_return_lines
                    ));
                }
            }
        }
        eprintln!("{name}: {small:?} → {large:?}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
