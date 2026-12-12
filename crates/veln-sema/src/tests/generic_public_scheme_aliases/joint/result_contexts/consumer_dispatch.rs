use super::*;

// Distinguish inference dispatch and arity exits from callable admission. The
// fixed first parameter is independent of U, even if inference/admission fails.
#[test]
fn ordinary_inferred_consumers_keep_independent_context() {
    check_dispatch("inferred");
}

#[test]
fn ordinary_explicit_consumers_keep_independent_context() {
    check_dispatch("explicit");
}

#[test]
fn extra_argument_consumers_keep_only_known_prefix_context() {
    check_dispatch("extra");
    check_dispatch("generic_extra");
    check_dispatch("explicit_extra");
}

#[test]
fn missing_argument_consumers_keep_supplied_prefix_context() {
    check_dispatch("missing");
    check_dispatch("generic_missing");
    check_dispatch("explicit_missing");
}

fn consumer(kind: &str, param: &str, argument: &str) -> (String, String) {
    let generic = matches!(
        kind,
        "inferred"
            | "explicit"
            | "generic_extra"
            | "generic_missing"
            | "explicit_extra"
            | "explicit_missing"
    );
    let params = match kind {
        "extra" => format!("x: {param}"),
        "generic_extra" | "explicit_extra" => format!("x: {param}, y: U"),
        "generic_missing" | "explicit_missing" => format!("x: {param}, y: U, z: U"),
        _ => format!("x: {param}, y: {}", if generic { "U" } else { "Int" }),
    };
    let suffix = match kind {
        "extra" | "inferred" | "explicit" => ", 1",
        "generic_extra" | "explicit_extra" => ", 1, 2",
        _ => "",
    };
    (
        format!(
            "fn consume{}({params}) -> () effects [net]\n ()\nend\n",
            if generic { "<U>" } else { "" }
        ),
        format!(
            "consume{}({argument}{suffix})",
            if kind.starts_with("explicit") {
                "<Int>"
            } else {
                ""
            }
        ),
    )
}

fn check_dispatch(kind: &str) {
    let arity_rejected = kind.contains("extra") || kind.contains("missing");
    for row in [false, true] {
        for (callee, shape) in [("chained", "bare"), ("local", "block")] {
            for argument in ["42", "argument()"] {
                for accepted in [false, true] {
                    if accepted && arity_rejected {
                        continue;
                    }
                    let call = format!(
                        "{callee}<Int>({}{argument})",
                        if row { "noisy, " } else { "" }
                    );
                    let wrapped = wrap_argument(&call, shape);
                    let (consumer, invocation) =
                        consumer(kind, if accepted { "Int" } else { "String" }, &wrapped);
                    let source = format!(
                        "fn identity<T, effect E>(x: T) -> T effects [stdio]\n x\nend\n\
                         fn apply<T, effect E>(f: fn(T) -> T effects [...E], x: T) -> T effects [...E]\n f(x)\nend\n\
                         fn noisy(x: Int) -> Int effects [stdio]\n x\nend\n\
                         fn argument() -> Int effects [fs]\n 42\nend\n\
                         pub fn exported = {}\npub fn chained = exported\n\
                         {consumer}fn wrapper() -> ()\n let local = chained\n {invocation}\n ()\nend\n\
                         pub fn caller() -> ()\n wrapper()\nend\n",
                        if row { "apply" } else { "identity" },
                    );
                    let (module, diagnostics) = analyze(&source);
                    let mut expected = Vec::new();
                    if argument == "argument()" {
                        expected.push("fs");
                    }
                    if accepted {
                        expected.extend(["net", "stdio"]);
                    }
                    let mut actual = TypeEnvironment::from_module(&module)
                        .function("wrapper")
                        .unwrap()
                        .effects
                        .clone();
                    actual.sort();
                    assert_eq!(actual, expected, "{kind}\n{source}\n{diagnostics:#?}");
                    assert_eq!(
                        diagnostics.len(),
                        expected.len()
                            + usize::from(!accepted)
                            + usize::from(
                                arity_rejected
                                    && (kind.starts_with("generic")
                                        || kind.starts_with("explicit"))
                            ),
                        "{kind}: {diagnostics:#?}"
                    );
                    if !accepted {
                        assert_parameter_result_rejection(&source, &call, &diagnostics);
                    }
                    let checked = facts(&module, "wrapper");
                    assert_eq!(checked.generic.len(), if accepted { 2 } else { 0 });
                    if accepted {
                        let instance = checked
                            .generic
                            .values()
                            .find(|instance| {
                                instance.target_name == if row { "apply" } else { "identity" }
                            })
                            .unwrap();
                        assert_eq!(instance.result, Type::int());
                    }
                }
            }
        }
    }
}

#[test]
fn rejected_dispatch_does_not_complete_locals_or_retain_row_instances() {
    for kind in [
        "inferred",
        "explicit",
        "extra",
        "missing",
        "generic_extra",
        "generic_missing",
        "explicit_extra",
        "explicit_missing",
    ] {
        for (callee, shape) in [("chained", "bare"), ("local", "block")] {
            let call = RESULT_CALL.replace("call<Int>", &format!("{callee}<Int>"));
            let (consumer, invocation) = consumer(kind, "String", &wrap_argument(&call, shape));
            let source = format!(
                "{RESULT_SETUP}{consumer}fn wrapper() -> ()\n let local = chained\n let xs = []\n {invocation}\n\
                 {callee}<String>(quiet, xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n"
            ).replace("fn consume(x: String) -> ()\n ()\nend\n", "");
            let (module, diagnostics) = analyze(&source);
            assert_eq!(
                diagnostics.len(),
                2 + usize::from(
                    (kind.contains("extra") || kind.contains("missing"))
                        && (kind.starts_with("generic") || kind.starts_with("explicit"))
                ),
                "{kind}: {diagnostics:#?}"
            );
            assert_parameter_result_rejection(&source, &call, &diagnostics);
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["fs"],
                "{kind}: {diagnostics:#?}"
            );
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), 1);
            assert_eq!(
                checked.generic.values().next().unwrap().params[1],
                Type::vec(Type::string())
            );
            assert!(checked.row_calls.is_empty());
        }
    }
}

// A failed consumer must not turn its attempted solution for U into a result
// constraint on independently evaluated calls, including calls inside Vec<U>.
#[test]
fn rejected_ordinary_solutions_are_not_independent_context() {
    for shape in ["bare", "block"] {
        let call = wrap_argument("chained<Int>(42)", shape);
        let (module, diagnostics) = analyze(&format!(
            "fn identity<T, effect E>(x: T) -> T effects [stdio]\n x\nend\n\
             pub fn chained = identity\n\
             fn rejected<T, effect E>(x: T) -> T effects [time]\n x\nend\n\
             pub fn rejected_alias = rejected\n\
             fn consume<U>(x: String, y: Vec<U>, z: U) -> () effects [net]\n ()\nend\n\
             fn wrapper() -> ()\n consume(rejected_alias<Int>(0), [{call}], \"text\")\n ()\nend\n\
             pub fn caller() -> ()\n wrapper()\nend\n"
        ));
        assert!(diagnostics.iter().any(|d| d.id == "type.mismatch"));
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["stdio"],
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn extra_arguments_have_no_invented_parameter_context() {
    for shape in ["bare", "block"] {
        let call = wrap_argument("chained<Int>(42)", shape);
        let (module, diagnostics) = analyze(&format!(
            "fn identity<T, effect E>(x: T) -> T effects [stdio]\n x\nend\n\
             pub fn chained = identity\n\
             fn rejected<T, effect E>(x: T) -> T effects [time]\n x\nend\n\
             pub fn rejected_alias = rejected\n\
             fn consume(x: String) -> () effects [net]\n ()\nend\n\
             fn wrapper() -> ()\n consume(rejected_alias<Int>(0), {call})\n ()\nend\n\
             pub fn caller() -> ()\n wrapper()\nend\n"
        ));
        assert!(diagnostics.iter().any(|d| d.id == "type.mismatch"));
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["stdio"],
            "{diagnostics:#?}"
        );
    }
}

// A scheme's arity exit must not discard its already fixed ordinary prefix.
// The enclosing transaction still rolls back nested facts and local completion.
#[test]
fn joint_explicit_arity_failures_keep_fixed_prefix_context_and_rollback() {
    for callee in ["consume", "sink", "local_consumer"] {
        for extra in [false, true] {
            for shape in ["bare", "block"] {
                let call = "exported<Int>(argument())";
                let suffix = if extra { ", 1, 2" } else { "" };
                let source = format!(
                    "fn identity<T, effect E>(x: T) -> T effects [stdio]\n x\nend\n\
                     pub fn exported = identity\n\
                     fn consume<U, effect F>(text: String, other: U) -> () effects [net]\n ()\nend\n\
                     pub fn sink = consume\n\
                     fn argument() -> Int effects [fs]\n 42\nend\n\
                     fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\n\
                     pub fn kept = keep\n\
                     fn wrapper() -> ()\n let local_consumer = sink\n let xs = []\n exported<Bool>(true)\n\
                     {callee}<Int>({}{suffix})\n\
                     kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                     pub fn caller() -> ()\n wrapper()\nend\n",
                    if shape == "block" {
                        format!("begin\n identity<Vec<Int>>(xs)\n {call}\n end")
                    } else {
                        call.to_owned()
                    }
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 5, "{source}\n{diagnostics:#?}");
                assert_eq!(
                    diagnostics
                        .iter()
                        .filter(|d| d.id == "core.call_arity_mismatch")
                        .count(),
                    1
                );
                assert_parameter_result_rejection(&source, call, &diagnostics);
                let mut effects = TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects
                    .clone();
                effects.sort();
                assert_eq!(effects, ["db", "fs", "stdio"], "{source}\n{diagnostics:#?}");
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 2);
                let instance = checked
                    .generic
                    .values()
                    .find(|instance| instance.target_name == "keep")
                    .unwrap();
                assert!(
                    checked
                        .generic
                        .values()
                        .any(|instance| instance.target_name == "identity"
                            && instance.result == Type::bool())
                );
                assert_eq!(instance.target_name, "keep");
                assert_eq!(instance.result, Type::vec(Type::string()));
            }
        }
    }
}

#[test]
fn joint_explicit_arity_recovery_uses_supplied_types_but_not_a_row_solution() {
    for callee in ["consume", "sink", "local_consumer"] {
        let (module, diagnostics) = analyze(&format!(
            "fn identity<T, effect E>(x: T) -> T effects [stdio]\n x\nend\n\
             pub fn exported = identity\n\
             fn consume<U, effect F>(first: U, cb: fn(Int) -> Int effects [...F], missing: Int) -> () effects [net]\n ()\nend\n\
             pub fn sink = consume\n\
             fn noisy(x: Int) -> Int effects [stdio]\n x\nend\n\
             fn wrapper() -> ()\n let local_consumer = sink\n\
             {callee}<String>(exported<Int>(42), noisy)\n ()\nend\n\
             pub fn caller() -> ()\n wrapper()\nend\n"
        ));
        assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "core.call_arity_mismatch")
        );
        assert!(diagnostics.iter().any(|d| d.id == "type.mismatch"));
        assert!(facts(&module, "wrapper").generic.is_empty());
        assert!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects
                .is_empty()
        );
    }
}

#[test]
fn joint_explicit_arity_recovery_does_not_invent_extra_or_call_bound_row_context() {
    for callee in ["consume", "sink", "local_consumer"] {
        for extra in [false, true] {
            let source = format!(
                "fn identity<T, effect E>(x: T) -> T effects [stdio]\n x\nend\n\
                 pub fn exported = identity\n\
                 fn callback(x: Int) -> Int effects [stdio]\n x\nend\n\
                 fn make<T, effect E>() -> fn(Int) -> Int effects [stdio] effects [fs]\n callback\nend\n\
                 pub fn factory = make\n\
                 fn consume<U, effect F>(first: String, cb: fn(Int) -> Int effects [...F], third: U) -> () effects [net]\n ()\nend\n\
                 pub fn sink = consume\n\
                 fn wrapper() -> ()\n let local_consumer = sink\n\
                 {callee}<Int>(exported<Int>(42), factory<Int>(){})\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n",
                if extra { ", 1, exported<Int>(42)" } else { "" }
            );
            let (module, diagnostics) = analyze(&source);
            assert_parameter_result_rejection(&source, "exported<Int>(42)", &diagnostics);
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "type.mismatch")
                    .count(),
                1,
                "{source}\n{diagnostics:#?}"
            );
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "core.call_arity_mismatch")
                    .count(),
                1
            );
            let mut effects = TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects
                .clone();
            effects.sort();
            assert_eq!(
                effects,
                if extra {
                    vec!["fs", "stdio"]
                } else {
                    vec!["fs"]
                },
                "{source}\n{diagnostics:#?}"
            );
            assert!(facts(&module, "wrapper").generic.is_empty());
        }
    }
}
