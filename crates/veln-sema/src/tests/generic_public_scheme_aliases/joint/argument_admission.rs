use super::*;

pub(super) fn assert_effects(module: &SurfaceModule, expected: &[&str], source: &str) {
    let mut actual = TypeEnvironment::from_module(module)
        .function("wrapper")
        .unwrap()
        .effects
        .clone();
    actual.sort();
    assert_eq!(actual, expected, "{source}");
}

#[test]
fn joint_argument_admission_checks_match_arms_not_recovery_types() {
    for (callee, branch, accepted, effects) in [
        (
            "renamed",
            "match true\n true => 42\n false => \"ok\"\n end",
            false,
            vec![],
        ),
        (
            "local",
            "match true\n true => 42\n false => \"ok\"\n end",
            false,
            vec![],
        ),
        (
            "renamed",
            "match true\n true => argument()\n false => \"ok\"\n end",
            false,
            vec!["fs"],
        ),
        (
            "renamed",
            "match true\n true => \"yes\"\n false => \"ok\"\n end",
            true,
            vec!["stdio"],
        ),
        (
            "renamed",
            "if true\n 42\n else\n \"ok\"\n end",
            false,
            vec![],
        ),
    ] {
        let source = format!(
            "fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
             pub fn renamed = take\nfn argument() -> Int effects [fs]\n 42\nend\n\
             fn wrapper() -> ()\n let local = renamed\n let bad = {callee}<String>({branch})\n ()\nend\n\
             pub fn caller() -> ()\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_effects(&module, &effects, &source);
        assert_eq!(
            diagnostics.len(),
            effects.len() + usize::from(!accepted),
            "{diagnostics:#?}"
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.mismatch")
                .count(),
            usize::from(!accepted),
            "{diagnostics:#?}"
        );
        assert_eq!(
            facts(&module, "wrapper").generic.len(),
            usize::from(accepted)
        );
    }
}

const NESTED: &str = "fn noisy<T, effect E>(x: Int) -> Int effects [stdio]\n x\nend\n\
    pub fn exported = noisy\npub fn chained = exported\n\
    fn argument() -> Int effects [fs]\n 42\nend\n";

fn nested_case(consumer: &str, expression: &str, argument: &str, accepted: bool, id: &str) {
    let (binders, suffix) = match consumer {
        "joint" => ("<U, effect F>", "<Int>"),
        "explicit" => ("<U>", "<Int>"),
        "inferred" => ("<U>", ""),
        "mono" => ("", ""),
        _ => unreachable!(),
    };
    let source = format!(
        "{NESTED}fn consume{binders}(x: Int, y: {}) -> () effects [net]\n ()\nend\n\
         pub fn sink = consume\nfn wrapper() -> ()\n let local = chained\n sink{suffix}({}, 1)\n ()\nend\n\
         pub fn caller() -> ()\n wrapper()\nend\n",
        if consumer == "mono" { "Int" } else { "U" },
        expression.replace("ARG", argument)
    );
    let (module, diagnostics) = analyze(&source);
    let mut expected = Vec::new();
    if argument == "argument()" {
        expected.push("fs");
    }
    if accepted {
        expected.extend(["net", "stdio"]);
    }
    assert_effects(&module, &expected, &source);
    assert_eq!(
        diagnostics.len(),
        expected.len() + usize::from(!accepted),
        "{source}\n{diagnostics:#?}"
    );
    if !accepted {
        assert!(diagnostics.iter().any(|d| d.id == id), "{diagnostics:#?}");
        assert!(facts(&module, "wrapper").generic.is_empty(), "{source}");
    } else if consumer == "joint" {
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 2);
        assert!(
            checked
                .generic
                .values()
                .any(|i| i.target_name == "noisy" && i.result == Type::int())
        );
        assert!(
            checked
                .generic
                .values()
                .any(|i| i.target_name == "consume" && i.result == Type::unit())
        );
    }
}

#[test]
fn joint_argument_admission_does_not_reinterpret_rejected_calls_as_monomorphic() {
    for (expression, id) in [
        ("local(ARG)", "type.explicit_type_arguments"),
        ("begin\n local(ARG)\n end", "type.explicit_type_arguments"),
        ("noisy<Int, String>(ARG)", "type.type_argument_count"),
        ("chained<Int, String>(ARG)", "type.type_argument_count"),
        ("exported<Missing>(ARG)", "name.unresolved"),
    ] {
        nested_case("joint", expression, "argument()", false, id);
    }
    for consumer in ["mono", "explicit", "inferred"] {
        for (expression, id) in [
            ("local(ARG)", "type.explicit_type_arguments"),
            ("chained<Missing>(ARG)", "name.unresolved"),
        ] {
            nested_case(consumer, expression, "argument()", false, id);
        }
    }
    for argument in ["42", "argument()"] {
        nested_case("joint", "local<Int>(ARG)", argument, true, "");
    }
}

#[test]
fn joint_argument_admission_keeps_rejection_before_a_valid_block_tail() {
    for consumer in ["joint", "mono", "explicit", "inferred"] {
        for (expression, accepted, id) in [
            (
                "begin\n let invalid = exported(ARG)\n 0\n end",
                false,
                "type.explicit_type_arguments",
            ),
            (
                "begin\n exported(ARG)\n 0\n end",
                false,
                "type.explicit_type_arguments",
            ),
            (
                "begin\n let invalid = exported<Int, String>(ARG)\n 0\n end",
                false,
                "type.type_argument_count",
            ),
            (
                "begin\n exported<Missing>(ARG)\n 0\n end",
                false,
                "name.unresolved",
            ),
            ("begin\n let valid = exported<Int>(ARG)\n 0\n end", true, ""),
        ] {
            for argument in ["42", "argument()"] {
                nested_case(consumer, expression, argument, accepted, id);
            }
        }
    }
}

#[test]
fn joint_argument_admission_rolls_back_hidden_completion_before_a_later_instance() {
    let source = format!(
        "{NESTED}fn consume<U, effect F>(x: Int, y: U) -> () effects [net]\n ()\nend\n\
         pub fn sink = consume\nfn identity<T>(x: T) -> T\n x\nend\n\
         fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\n\
         pub fn kept = keep\nfn wrapper() -> ()\n let xs = []\n\
         sink<Int>(begin\n let invalid = exported(argument())\n let alias = xs\n identity<Vec<Int>>(alias)\n 0\n end, 1)\n\
         let result = kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
         pub fn caller() -> ()\n wrapper()\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert_effects(&module, &["db", "fs"], &source);
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "type.explicit_type_arguments")
            .count(),
        1
    );
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "effect.missing_public")
            .count(),
        2
    );
    let checked = facts(&module, "wrapper");
    assert_eq!(checked.generic.len(), 1);
    let instance = checked.generic.values().next().unwrap();
    assert_eq!(instance.target_name, "keep");
    assert_eq!(instance.params.as_slice(), &[Type::vec(Type::string())]);
    assert_eq!(instance.result, Type::vec(Type::string()));
    assert!(checked.row_calls.is_empty());
}

#[test]
fn joint_argument_admission_preserves_pattern_refinement() {
    for (setup, branch) in [
        ("", "match state\n Ready => state\n Closed => Ready\n end"),
        (
            "let alias = state",
            "match alias\n Ready => state\n Closed => Ready\n end",
        ),
        (
            "let record = {state: state}",
            "match record.state\n Ready => record.state\n Closed => Ready\n end",
        ),
        (
            "let record = {state: state}\n let alias = record",
            "match alias.state\n Ready => record.state\n Closed => Ready\n end",
        ),
        (
            "",
            "match state\n Closed => Ready\n remaining => remaining\n end",
        ),
    ] {
        let source = format!(
            "type State\n Ready\n Closed\nend\n\
             fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
             pub fn renamed = take\nfn wrapper(state: State) -> ()\n {setup}\n\
             let good = renamed<State::Ready>({branch})\n ()\nend\n\
             pub fn caller(state: State) -> ()\n wrapper(state)\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_effects(&module, &["stdio"], &source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert_eq!(facts(&module, "wrapper").generic.len(), 1);
    }
}

#[test]
fn joint_argument_admission_has_bounded_rejection_work() {
    let work = [16, 32, 64].map(|count| {
        let mut source = format!(
            "{NESTED}fn consume<U, effect F>(x: Int, y: U) -> () effects [net]\n ()\nend\n\
             pub fn sink = consume\nfn take<T, effect E>(x: T) -> T effects [stdio]\n x\nend\n\
             pub fn renamed = take\nfn wrapper() -> ()\n"
        );
        for _ in 0..count {
            source.push_str(" sink<Int>(begin\n let bad = exported<Int, String>(argument())\n 0\n end, 1)\n renamed<String>(match true\n true => argument()\n false => \"ok\"\n end)\n");
        }
        source.push_str(" ()\nend\n");
        let start = std::time::Instant::now();
        let parsed = parse(&SourceFile::new("main.veln", &source));
        assert!(parsed.diagnostics.is_empty());
        let parse_time = start.elapsed();
        let start = std::time::Instant::now();
        let module = lower_surface_ast(&parsed.tree);
        let lower_time = start.elapsed();
        crate::aggregate_type_join::reset_work();
        let start = std::time::Instant::now();
        let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        let analyze_time = start.elapsed();
        assert_eq!(diagnostics.len(), count * 2);
        let work = clones + crate::aggregate_type_join::take_work();
        assert_effects(&module, &["fs"], &source);
        assert!(facts(&module, "wrapper").generic.is_empty());
        eprintln!("joint rejected pairs={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={analyze_time:?}, work={work}");
        work
    });
    for pair in work.windows(2) {
        assert!(pair[1] <= pair[0] * 3, "{work:?}");
    }
}

#[test]
fn joint_argument_admission_preserves_compiler_known_typed_call_statements() {
    let source = "fn consume<U, effect F>(x: Int, y: U) -> () effects [net]\n ()\nend\n\
        pub fn sink = consume\nfn wrapper() -> ()\n\
        sink<Int>(begin\n let channel = channel::bounded<Int>(2)\n 0\n end, 1)\n ()\nend\n\
        pub fn caller() -> ()\n wrapper()\nend\n";
    let (module, diagnostics) = analyze(source);
    assert_effects(&module, &["concurrency", "net"], source);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(diagnostics.iter().all(|d| d.id == "effect.missing_public"));
    assert_eq!(facts(&module, "wrapper").generic.len(), 1);
}

#[test]
fn joint_argument_admission_does_not_invent_or_leak_pattern_refinement() {
    for (branch, id) in [
        (
            "match state\n Ready => Closed\n Closed => Ready\n end",
            "type.variant_mismatch",
        ),
        (
            "match state\n Ready => begin\n let state = Closed\n state\n end\n Closed => Ready\n end",
            "name.duplicate",
        ),
        (
            "match begin\n state\n end\n Ready => state\n Closed => Ready\n end",
            "type.variant_mismatch",
        ),
        (
            "begin\n let ignored = match state\n Closed => Ready\n Ready => state\n end\n state\n end",
            "type.variant_mismatch",
        ),
    ] {
        let source = format!(
            "type State\n Ready\n Closed\nend\n\
             fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
             pub fn renamed = take\nfn wrapper(state: State) -> ()\n\
             let bad = renamed<State::Ready>({branch})\n ()\nend\n\
             pub fn caller(state: State) -> ()\n wrapper(state)\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_effects(&module, &[], &source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, id, "{diagnostics:#?}");
        assert!(facts(&module, "wrapper").generic.is_empty());
    }
}
