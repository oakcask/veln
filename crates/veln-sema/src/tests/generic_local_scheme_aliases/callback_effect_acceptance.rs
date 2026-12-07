use super::callback_constraints::{CALLBACK_IDENTITY, CALLBACK_SHAPES};
use super::*;

const ARGUMENT: &str = "fn argument() -> Int effects [time]\n 42\nend\n";

#[test]
fn generic_local_scheme_aliases_ambiguous_callbacks_keep_only_argument_effects() {
    for (parameter, argument) in CALLBACK_SHAPES {
        for callee in ["invoke", "call"] {
            for later in ["", " let too_late: Vec<Int> = rejected\n"] {
                let source = format!(
                    "{CALLBACK_IDENTITY}{ARGUMENT}fn empty<T>() -> Vec<T>\n []\nend\nfn invoke<T>(callback: {parameter}, n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> ()\n let id = identity\n let call = invoke\n let pending = empty()\n let rejected = {callee}({argument}, argument())\n{later} let n = id(42)\n let s = id(\"ok\")\n let fixed: Vec<String> = pending\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "type.generic_ambiguity");
                assert_eq!(
                    TypeEnvironment::from_module(&module)
                        .function("wrapper")
                        .unwrap()
                        .effects,
                    ["time"],
                    "{source}"
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 3, "{source}");
                assert!(checked.generic_values.is_empty());
                assert!(checked.generic.values().all(|i| i.target_name != "invoke"));
                for ty in [Type::int(), Type::string()] {
                    assert!(checked.generic.values().any(|i| i.target_name == "identity"
                        && i.params == vec![ty.clone()]
                        && i.result == ty));
                }
                assert!(
                    checked
                        .generic
                        .values()
                        .any(|i| i.target_name == "empty" && i.result == Type::vec(Type::string()))
                );
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_completed_callbacks_keep_callee_and_argument_effects() {
    for (parameter, argument) in CALLBACK_SHAPES {
        for callee in ["invoke", "call"] {
            for (params, args, annotation) in [
                (
                    format!("callback: {parameter}, n: Int"),
                    format!("{argument}, argument()"),
                    ": Vec<Int>",
                ),
                (
                    format!("callback: {parameter}, n: T"),
                    format!("{argument}, argument()"),
                    "",
                ),
                (
                    format!("n: T, callback: {parameter}"),
                    format!("argument(), {argument}"),
                    "",
                ),
            ] {
                let source = format!(
                    "{CALLBACK_IDENTITY}{ARGUMENT}fn invoke<T>({params}) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> ()\n let id = identity\n let call = invoke\n let selected{annotation} = {callee}({args})\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "effect.missing_public");
                assert_eq!(
                    TypeEnvironment::from_module(&module)
                        .function("wrapper")
                        .unwrap()
                        .effects,
                    ["stdio", "time"],
                    "{source}"
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 1);
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "invoke");
                assert_eq!(instance.result, Type::vec(Type::int()));
                assert!(!instance.params.iter().any(Type::contains_unknown));
                assert_eq!(checked.generic_values.len(), 1);
                let callback = checked.generic_values.values().next().unwrap();
                assert_eq!(callback.target_name, "identity");
                assert_eq!(callback.ty.render(), "fn(Int) -> Int");
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_result_only_pending_keeps_initializer_effects() {
    for callee in ["invoke", "call"] {
        let source = format!(
            "{ARGUMENT}fn invoke<T>(n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> ()\n let call = invoke\n let pending = {callee}(argument())\n let fixed: Vec<Int> = pending\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["stdio", "time"]
        );
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 1);
        assert!(checked.generic_values.is_empty());
        let instance = checked.generic.values().next().unwrap();
        assert_eq!(instance.target_name, "invoke");
        assert_eq!(instance.params, vec![Type::int()]);
        assert_eq!(instance.result, Type::vec(Type::int()));
    }
}

#[test]
fn generic_local_scheme_aliases_keep_enclosing_callback_result_context_effects() {
    for (result, body) in [
        ("Vec<Int>", "call(id, argument())"),
        ("Vec<Int>", "begin\n call(id, argument())\n end"),
        (
            "Vec<Int>",
            "if true\n call(id, argument())\n else\n []\n end",
        ),
        ("{items: Vec<Int>}", "{items: call(id, argument())}"),
        ("Vec<Vec<Int>>", "[call(id, argument())]"),
        ("()", "consume(call(id, argument()))"),
        ("Vec<Int>", "transport(call(id, argument()))"),
    ] {
        let source = format!(
            "{CALLBACK_IDENTITY}{ARGUMENT}fn invoke<T>(callback: fn(T) -> T, n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn consume(value: Vec<Int>) -> ()\n ()\nend\nfn transport<T>(value: T) -> T\n value\nend\nfn wrapper() -> {result}\n let id = identity\n let call = invoke\n {body}\nend\npub fn entry() -> {result} effects [time]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public", "{source}");
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["stdio", "time"],
            "{source}"
        );
        let checked = facts(&module, "wrapper");
        assert_eq!(
            checked.generic.len(),
            if body.starts_with("transport") { 2 } else { 1 }
        );
        assert_eq!(checked.generic_values.len(), 1);
    }
}

#[test]
fn generic_local_scheme_aliases_phantom_callbacks_cannot_publish_callee_effects() {
    for (parameter, argument) in CALLBACK_SHAPES {
        let source = format!(
            "fn identity<U>(value: Int) -> Int\n value\nend\n{ARGUMENT}fn invoke<T>(callback: {parameter}, n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> ()\n let id = identity\n let call = invoke\n let rejected = call({argument}, argument())\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.generic_ambiguity");
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["time"]
        );
        let checked = facts(&module, "wrapper");
        assert!(checked.generic.is_empty());
        assert!(checked.generic_values.is_empty());
    }
}

#[test]
fn generic_local_scheme_aliases_comparison_results_do_not_constrain_call_operands() {
    let source = format!(
        "{CALLBACK_IDENTITY}{ARGUMENT}fn invoke<T>(callback: fn(T) -> T, value: T) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> Bool\n let id = identity\n let call = invoke\n call(id, argument()) == []\nend\npub fn entry() -> Bool effects [time]\n wrapper()\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects,
        ["stdio", "time"]
    );
    let checked = facts(&module, "wrapper");
    assert_eq!(checked.generic.len(), 1);
    assert_eq!(checked.generic_values.len(), 1);
}
