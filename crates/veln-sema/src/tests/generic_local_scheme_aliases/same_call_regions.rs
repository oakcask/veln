use super::*;

const DECLARATIONS: &str = "fn choose<T>(fixed: Vec<Int>, value: T) -> T\n value\nend\nfn noisy<T>(value: T) -> T effects [stdio]\n value\nend\n";

// Body acceptance and effect inference must agree when a sibling completes
// a lexical monotype used inside a separately visited block or pattern arm.
#[test]
fn generic_local_scheme_aliases_transport_same_call_completion_into_regions() {
    for (pick, call) in [("choose", "noisy"), ("pick", "call")] {
        for argument in [
            format!("begin\n let n = {call}(ys)\n n\n end"),
            format!("match Some(ys)\n Some(n) => {call}(n)\n None => []\n end"),
            format!(
                "match Some(ys)\n Some(n) => begin\n let saved = n\n let result = {call}(saved)\n result\n end\n None => []\n end"
            ),
        ] {
            let source = format!(
                "{DECLARATIONS}fn wrapper() -> ()\n let pick = choose\n let call = noisy\n let xs = []\n let ys = xs\n let result = {pick}(xs, {argument})\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), 2, "{source}");
            for (owner, arity) in [("choose", 2), ("noisy", 1)] {
                let instance = checked
                    .generic
                    .values()
                    .find(|instance| instance.target_name == owner)
                    .unwrap();
                assert_eq!(instance.result, Type::vec(Type::int()), "{source}");
                assert_eq!(
                    instance.params,
                    vec![Type::vec(Type::int()); arity],
                    "{source}"
                );
            }
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["stdio"],
                "{source}\n{diagnostics:#?}"
            );
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public");
            let (_, diagnostics) = analyze(&source.replace(
                "pub fn entry() -> ()",
                "pub fn entry() -> () effects [stdio]",
            ));
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        }
    }
}

#[test]
fn generic_local_scheme_aliases_same_call_regions_have_bounded_work() {
    let mut inferred = Vec::new();
    for mode in ["block", "match", "match_block"] {
        let mut measurements = Vec::new();
        for count in [32, 64, 128] {
            let source = same_call_region_workload(mode, count);
            let (work, effects) = measure_same_call_region_workload(&source, mode, count);
            measurements.push(work);
            inferred.push(effects);
        }
        for pair in measurements.windows(2) {
            assert!(pair[1] <= pair[0] * 3, "{mode}: {measurements:?}");
        }
    }
    assert!(
        inferred.iter().all(|effects| effects == &["stdio"]),
        "{inferred:?}"
    );
}

// Keep generated source construction out of the measurement so parse,
// lower, and analysis costs retain separate observations.
fn same_call_region_workload(mode: &str, count: usize) -> SourceFile {
    let mut body = String::new();
    for index in 0..count {
        let argument = match mode {
            "block" => format!("begin\n let n = call(saved{index})\n n\n end"),
            "match" => {
                format!("match Some(saved{index})\n Some(n) => call(n)\n None => []\n end")
            }
            _ => format!(
                "match Some(saved{index})\n Some(n) => begin\n let result = call(n)\n result\n end\n None => []\n end"
            ),
        };
        body.push_str(&format!(" let value{index} = []\n let saved{index} = value{index}\n let _ = pick(value{index}, {argument})\n"));
    }
    SourceFile::new(
        "main.veln",
        format!(
            "{DECLARATIONS}fn wrapper() -> ()\n let pick = choose\n let call = noisy\n{body} ()\nend\n"
        ),
    )
}

fn measure_same_call_region_workload(
    source: &SourceFile,
    mode: &str,
    count: usize,
) -> (usize, Vec<String>) {
    let started = std::time::Instant::now();
    let parsed = parse(source);
    assert!(parsed.diagnostics.is_empty());
    let parse_time = started.elapsed();
    let started = std::time::Instant::now();
    let module = lower_surface_ast(&parsed.tree);
    let lower_time = started.elapsed();
    crate::aggregate_type_join::reset_work();
    let started = std::time::Instant::now();
    let (diagnostics, clones) =
        crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
    let analyze_time = started.elapsed();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let work = clones + crate::aggregate_type_join::take_work();
    eprintln!(
        "same-call region {mode} count={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={analyze_time:?}, work={work}"
    );
    let effects = TypeEnvironment::from_module(&module)
        .function("wrapper")
        .unwrap()
        .effects
        .clone();
    (work, effects)
}

#[test]
fn generic_local_scheme_aliases_rejected_region_calls_do_not_export_completion() {
    for (pick, call) in [("choose", "noisy"), ("pick", "call")] {
        for argument in [
            format!("begin\n let n = {call}(ys)\n n\n end"),
            format!("match Some(ys)\n Some(n) => {call}(n)\n None => []\n end"),
            format!(
                "match Some(ys)\n Some(n) => begin\n let saved = n\n {call}(saved)\n end\n None => []\n end"
            ),
        ] {
            for callback_rejection in [false, true] {
                let (binders, parameters, rejected_argument, expected_error) = if callback_rejection
                {
                    (
                        "T, U",
                        "callback: fn(U) -> U, n: Int",
                        "id, argument()",
                        "type.generic_ambiguity",
                    )
                } else {
                    ("T", "flag: Bool", "argument()", "type.mismatch")
                };
                let source = format!(
                    "{IDENTITY}fn choose<{binders}>(fixed: Vec<Int>, value: T, {parameters}) -> T effects [time]\n value\nend\nfn noisy<T>(value: T) -> T effects [stdio]\n value\nend\nfn argument() -> Int effects [process]\n 42\nend\nfn after<T>(value: T) -> T effects [random]\n value\nend\nfn wrapper() -> ()\n let pick = choose\n let call = noisy\n let id = identity\n let xs = []\n let ys = xs\n let rejected = {pick}(xs, {argument}, {rejected_argument})\n let fixed: Vec<String> = ys\n let result = after(xs)\n let s = id(\"independent\")\n let n = id(42)\n ()\nend\npub fn entry() -> () effects [process, random]\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, expected_error, "{source}");
                assert_eq!(
                    TypeEnvironment::from_module(&module)
                        .function("wrapper")
                        .unwrap()
                        .effects,
                    ["process", "random"],
                    "{source}"
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 3, "{source}");
                assert!(
                    checked
                        .generic
                        .values()
                        .any(|instance| instance.target_name == "after"
                            && instance.params == [Type::vec(Type::string())]
                            && instance.result == Type::vec(Type::string())),
                    "{source}"
                );
                assert!(checked.generic.values().all(|instance| {
                    ["after", "identity"].contains(&instance.target_name.as_str())
                }));
                assert!(checked.generic_values.is_empty());
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_completed_regions_keep_arm_scopes_and_alias_groups() {
    for (pick, call) in [("choose", "noisy"), ("pick", "call")] {
        let source = format!(
            "{DECLARATIONS}fn n() -> String\n \"outer\"\nend\nfn wrapper() -> ()\n let pick = choose\n let call = noisy\n let xs = []\n let ys = xs\n let result = {pick}(xs, match Some(ys)\n Some(n) => begin\n let local = []\n let saved = local\n let fixed: Vec<String> = saved\n let _ = {call}(n)\n ()\n end\n None => begin\n let local = []\n let saved = local\n let fixed: Vec<Bool> = saved\n let _ = {call}(n)\n ()\n end\n end)\n let _ = {call}(n)\n let _ = {call}(ys)\n ()\nend\npub fn entry() -> () effects [stdio]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["stdio"]
        );
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 5, "{source}");
        let vector = Type::vec(Type::int());
        let mut results = checked
            .generic
            .values()
            .filter(|instance| {
                if instance.target_name == "choose" {
                    assert_eq!(instance.params, [vector.clone(), Type::unit()]);
                    assert_eq!(instance.result, Type::unit());
                    false
                } else {
                    assert_eq!(instance.target_name, "noisy");
                    assert_eq!(
                        instance.params.as_slice(),
                        std::slice::from_ref(&instance.result)
                    );
                    true
                }
            })
            .map(|instance| instance.result.render())
            .collect::<Vec<_>>();
        results.sort();
        assert_eq!(
            results,
            ["Vec<Int>", "Vec<Int>", "fn() -> String", "fn() -> String"]
        );
    }
}
