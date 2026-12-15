use super::fixture::{analyze, facts};
use super::*;

const DECLARATIONS: &str = "fn fix<T>(xs: Vec<T>, ignored: Float) -> ()\n ()\nend\n\
    fn head<T>(xs: Vec<T>) -> T\n head<T>(xs)\nend\n\
    fn empty_float(xs: Vec<Float>) -> Float\n 1.0\nend\n\
    fn identity<T>(x: T) -> T\n x\nend\n\
    fn noisy<T>(x: T) -> T effects [random]\n x\nend\n\
    fn argument() -> Int effects [fs]\n 1\nend\n    fn float_argument() -> Float effects [fs]\n 1.0\nend\n\
    fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
    fn keep<T, effect E>(xs: Vec<T>) -> Vec<T>\n xs\nend\npub fn kept = keep\n\
    fn complete(xs: Vec<Int>) -> () effects [db]\n ()\nend\n";

fn prefix_source(
    prefix: &str,
    invalid: bool,
    explicit: bool,
    reverse: bool,
    later: bool,
) -> String {
    let noisy = if explicit && !invalid {
        "noisy<Float>(float_argument())"
    } else {
        "noisy(argument())"
    };
    let fixed = format!(
        "(begin\n fix<Float>(xs, {prefix})\n {} head(xs)\nend)",
        if invalid { "complete(xs)\n" } else { "" }
    );
    let expression = if reverse {
        format!("{noisy} + {fixed}")
    } else {
        format!("{fixed} + {noisy}")
    };
    let accepted = !invalid && explicit;
    let later = if later {
        let ty = if accepted { "Float" } else { "String" };
        format!("kept<{ty}>(xs)\n let fixed: Vec<{ty}> = xs\n")
    } else {
        String::new()
    };
    format!(
        "{DECLARATIONS}fn wrapper() -> ()\n let xs = []\n let before = kept<Bool>([true])\n\
         sink<Int>(begin\n let value = {expression}\n 0\nend)\n {later} ()\nend\n\
         pub fn caller() -> ()\n wrapper()\nend\n"
    )
}

// Compiler contract: source-order prefix admission must use known numeric
// context even in shape-only queries. Rejected prefixes cannot fabricate a
// Float completion; rejected enclosing calls cannot publish valid scratch ones.
#[test]
fn numeric_contextual_prefix_admission_matches_body_facts_and_effects() {
    for (prefix, invalid) in [
        ("head([]) + 1.0", false),
        ("-head([])", false),
        ("head<Float>([]) + 1.0", false),
        ("empty_float([]) + 1.0", false),
        ("identity(1) + 1.0", true),
        ("1", true),
        (
            "if head([]) < empty_float([])\n 1.0\n else\n 2.0\n end",
            false,
        ),
        (
            "if head([]) < head<Float>([])\n 1.0\n else\n 2.0\n end",
            false,
        ),
        (
            "if identity(1) < empty_float([])\n 1.0\n else\n 2.0\n end",
            true,
        ),
        (
            "if identity(1) < head<Float>([])\n 1.0\n else\n 2.0\n end",
            true,
        ),
        (
            "begin\n let known: Float = 1.0\n if head([]) < known\n 1.0\n else\n 2.0\n end\n end",
            false,
        ),
        (
            "begin\n let known = empty_float\n if head([]) < known([])\n 1.0\n else\n 2.0\n end\n end",
            false,
        ),
    ] {
        for explicit in [false, true] {
            for reverse in [false, true] {
                for later in [false, true] {
                    let source = prefix_source(prefix, invalid, explicit, reverse, later);
                    assert_prefix_evidence(&source, invalid, explicit, later);
                }
            }
        }
    }
}

// The fixed peer is recursively composed, not necessarily an immediate leaf
// or call. Both comparisons and the enclosing sum must be order independent.
#[test]
fn numeric_structured_literal_peers_preserve_admission_completion_and_effects() {
    assert_structured_peers(&[
        "-1.0",
        "(begin\n 1.0\nend)",
        "(if true\n 1.0\nelse\n 2.0\nend)",
        "(1.0 + (2.0 * -1.0))",
    ]);
}

#[test]
fn numeric_structured_call_peers_preserve_admission_completion_and_effects() {
    assert_structured_peers(&[
        "-empty_float([])",
        "(begin\n empty_float([])\nend)",
        "(if true\n empty_float([])\nelse\n -empty_float([])\nend)",
        "(empty_float([]) + (1.0 + empty_float([])))",
    ]);
}

#[test]
fn numeric_structured_scoped_peers_preserve_admission_completion_and_effects() {
    assert_structured_peers(&[
        "(begin\n let known = -empty_float([])\n known\nend)",
        "(begin\n let known = empty_float\n known([])\nend)",
        "(match true\n true => -1.0\n false => 2.0\nend)",
        "(begin\n let ys = []\n fix<Float>(ys, 0.0)\n head(ys)\nend)",
        "(begin\n let chosen = identity\n chosen<Float>(1.0)\nend)",
    ]);
}

fn assert_structured_peers(peers: &[&str]) {
    for peer in peers {
        for invalid in [false, true] {
            for comparison_reverse in [false, true] {
                let head = if invalid { "identity(1)" } else { "head([])" };
                let comparison = if comparison_reverse {
                    format!("{peer} > {head}")
                } else {
                    format!("{head} < {peer}")
                };
                let prefix = format!("if {comparison}\n 1.0\n else\n 2.0\n end");
                for explicit in [false, true] {
                    for reverse in [false, true] {
                        for later in [false, true] {
                            let source = prefix_source(&prefix, invalid, explicit, reverse, later);
                            assert_prefix_evidence(&source, invalid, explicit, later);
                        }
                    }
                }
            }
        }
    }
}

fn assert_prefix_evidence(source: &str, invalid: bool, explicit: bool, later: bool) {
    let accepted = !invalid && explicit;
    let (module, diagnostics) = analyze(source);
    let effects: &[&str] = if invalid {
        &["db", "fs", "random"]
    } else if accepted {
        &["fs", "net", "random"]
    } else {
        &["fs"]
    };
    assert_prefix_diagnostics(
        source,
        &diagnostics,
        invalid,
        accepted,
        later,
        effects.len(),
    );
    super::fixture::assert_effects(&module, effects, source);
    assert_prefix_instances(&module, source, accepted, later);
    if accepted {
        let declared = source.replace(
            "pub fn caller() -> ()",
            "pub fn caller() -> () effects [fs, net, random]",
        );
        let (module, diagnostics) = analyze(&declared);
        assert!(diagnostics.is_empty(), "{declared}\n{diagnostics:#?}");
        assert!(lower_checked_surface_module(&module).diagnostics.is_empty());
    }
}

fn assert_prefix_diagnostics(
    source: &str,
    diagnostics: &[Diagnostic],
    invalid: bool,
    accepted: bool,
    later: bool,
    effect_count: usize,
) {
    let incomplete = diagnostics
        .iter()
        .filter(|d| d.id == "type.local_inference_incomplete")
        .collect::<Vec<_>>();
    assert_eq!(
        incomplete.len(),
        usize::from(!accepted && !later),
        "{source}\n{diagnostics:#?}"
    );
    if let Some(error) = incomplete.first() {
        let span = error.span.as_ref().unwrap();
        assert_eq!(&source[span.start.offset..span.end.offset], "xs");
    }
    let errors = diagnostics
        .iter()
        .filter(|d| d.id != "effect.missing_public" && d.id != "type.local_inference_incomplete")
        .collect::<Vec<_>>();
    assert_eq!(
        errors.len(),
        usize::from(!accepted),
        "{source}\n{diagnostics:#?}"
    );
    if !accepted {
        let error = errors[0];
        assert_eq!(error.id, "type.mismatch", "{source}\n{error:#?}");
        let span = error.span.as_ref().unwrap();
        let failed = &source[span.start.offset..span.end.offset];
        assert_eq!(
            failed,
            if invalid { "1" } else { "argument()" },
            "{source}\n{error:#?}"
        );
        assert!(format!("{:?}", error.details).contains("call_argument"));
        assert_eq!(error.message, "expected `Float`, but found `Int`");
    }
    assert_eq!(
        diagnostics.len(),
        errors.len() + incomplete.len() + effect_count,
        "{source}\n{diagnostics:#?}"
    );
}

fn assert_prefix_instances(
    module: &super::fixture::Fixture,
    source: &str,
    accepted: bool,
    later: bool,
) {
    let checked = facts(module, "wrapper");
    // The enclosing acceptance boundary keeps the explicit noisy instance only
    // on commit; rejected scratch instances cannot survive with their effects.
    assert_eq!(
        checked
            .generic
            .values()
            .filter(|i| i.target_name == "noisy")
            .count(),
        usize::from(accepted),
        "{source}"
    );
    assert_eq!(
        checked.generic.values().any(|i| i.target_name == "consume"),
        accepted,
        "{source}"
    );
    let selected = checked
        .generic
        .values()
        .filter(|i| i.target_name == "identity")
        .collect::<Vec<_>>();
    assert_eq!(
        selected.len(),
        usize::from(accepted && source.contains("let chosen = identity")),
        "{source}"
    );
    for instance in selected {
        assert_eq!(instance.result, Type::float());
    }
    let keeps = checked
        .generic
        .values()
        .filter(|i| i.target_name == "keep")
        .collect::<Vec<_>>();
    assert_eq!(keeps.len(), 1 + usize::from(later), "{source}");
    // Earlier accepted facts survive, even if the surrounding call rolls back.
    assert!(
        keeps.iter().any(|i| i.params == [Type::vec(Type::bool())]),
        "{source}"
    );
    if later {
        let ty = if accepted {
            Type::float()
        } else {
            Type::string()
        };
        assert_eq!(
            keeps
                .iter()
                .filter(|i| i.params == [Type::vec(ty.clone())])
                .count(),
            1,
            "{source}"
        );
    }
}

#[test]
fn numeric_contextual_prefix_literal_queries_have_bounded_work() {
    contextual_prefix_work("literal", "head([]) + 1.0");
}

#[test]
fn numeric_contextual_prefix_fixed_queries_have_bounded_work() {
    contextual_prefix_work(
        "fixed",
        "if head([]) < empty_float([])\n 1.0\n else\n 2.0\n end",
    );
}

#[test]
fn numeric_contextual_prefix_structured_queries_have_bounded_work() {
    contextual_prefix_work(
        "structured",
        "if head([]) < (begin\n if true\n -empty_float([]) + 1.0\n else\n 2.0\n end\n end)\n 1.0\n else\n 2.0\n end",
    );
}

fn contextual_prefix_work(label: &str, prefix: &str) {
    let measurements = [16, 32, 64].map(|depth| {
            let mut expression = "head(xs)".to_owned();
            for _ in 0..depth {
                expression = format!(
                    "identity({expression}) + (begin\n let alias = xs\n fix<Float>(alias, {prefix})\n head(alias)\nend)"
                );
            }
            let source = format!(
                "{DECLARATIONS}fn wrapper() -> ()\n let xs = []\n let value = {expression}\n let fixed: Vec<Float> = xs\n ()\nend\n"
            );
            let started = std::time::Instant::now();
            let parsed = parse(&SourceFile::new("main.veln", source));
            assert!(parsed.diagnostics.is_empty());
            let parse_time = started.elapsed();
            let started = std::time::Instant::now();
            let module = lower_surface_ast(&parsed.tree);
            let lower_time = started.elapsed();
            crate::operator_rules::take_numeric_shape_work();
            crate::operator_rules::take_numeric_shape_work_details();
            crate::aggregate_type_join::reset_work();
            crate::aggregate_type_join::reset_bounded_frames();
            let started = std::time::Instant::now();
            let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| {
                analyze_surface_module(&module)
            });
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            let work = clones + crate::aggregate_type_join::take_work()
                + crate::aggregate_type_join::take_bounded_frames();
            eprintln!("numeric contextual prefix {label} depth={depth}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}", started.elapsed());
            let numeric = crate::operator_rules::take_numeric_shape_work_details();
            eprintln!("numeric contextual prefix {label} depth={depth}: {numeric:?}");
            [work, numeric.references, numeric.captures, numeric.facts, numeric.private_visits]
        });
    // A conclusive small peer must not reopen the growing generic operand at
    // every prefix. This absolute cap also catches a reduced quadratic multiplier.
    assert!(measurements[2][0] < 1_000_000, "{label}: {measurements:?}");
    for pair in measurements.windows(2) {
        // Include preparation and cache-hit work, not just type clones.
        for category in 0..pair[0].len() {
            assert!(
                pair[1][category] <= pair[0][category] * 5 + 64,
                "{label} category={category}: {measurements:?}"
            );
        }
    }
}

#[test]
fn numeric_recursive_peer_queries_have_bounded_work() {
    let measurements = [16, 32, 64].map(|depth| {
        let source = recursive_peer_source(depth);
        let started = std::time::Instant::now();
        let parsed = parse(&SourceFile::new("main.veln", &source));
        assert!(parsed.diagnostics.is_empty());
        let parse_time = started.elapsed();
        let started = std::time::Instant::now();
        let module = lower_surface_ast(&parsed.tree);
        let lower_time = started.elapsed();
        crate::aggregate_type_join::reset_work();
        crate::aggregate_type_join::reset_bounded_frames();
        let started = std::time::Instant::now();
        let ((module, diagnostics), clones) = crate::semantic_model::measure_type_clone_nodes(|| super::fixture::from_module(module));
        let analyze_time = started.elapsed();
        let work = clones + crate::aggregate_type_join::take_work() + crate::aggregate_type_join::take_bounded_frames();
        eprintln!("numeric recursive peer depth={depth}: parse={parse_time:?}, lower={lower_time:?}, analyze={analyze_time:?}, work={work}");
        assert_prefix_diagnostics(&source, &diagnostics, false, false, true, 1);
        super::fixture::assert_effects(&module, &["fs"], &source);
        assert_prefix_instances(&module, &source, false, true);
        work
    });
    for pair in measurements.windows(2) {
        assert!(pair[1] <= pair[0] * 2 + 64, "{measurements:?}");
    }
}

fn recursive_peer_source(depth: usize) -> String {
    let mut peer = "-empty_float([])".to_owned();
    for _ in 0..depth {
        peer = format!("(if head([]) < {peer}\n 1.0\n else\n 2.0\n end)");
    }
    let prefix = format!("if head([]) < {peer}\n 1.0\n else\n 2.0\n end");
    prefix_source(&prefix, false, false, false, true)
}
