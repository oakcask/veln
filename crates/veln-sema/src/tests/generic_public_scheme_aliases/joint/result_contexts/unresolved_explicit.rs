use super::*;

// Failure before explicit-instance indexing retains individually written context,
// without accepting the unresolved ordinary binder or completing argument locals.
#[test]
fn unresolved_explicit_consumers_keep_fixed_context_and_rollback() {
    for binders in ["<T, U>", "<T, U, effect R>"] {
        for consumer in ["consume", "published", "local_consumer"] {
            for shape in ["bare", "block"] {
                for (explicit, earlier) in [("Missing", false), ("Int", false), ("Missing", true)] {
                    for (written, call) in [
                        ("String", "renamed<Int>(argument())"),
                        (
                            "{known: String, missing: Missing}",
                            "renamed<{known: Int, missing: Int}>({known: argument(), missing: 1})",
                        ),
                        (
                            "Vec<{known: String, missing: Missing}>",
                            "renamed<Vec<{known: Int, missing: Int}>>([{known: argument(), missing: 1}])",
                        ),
                    ] {
                        let unresolved = usize::from(explicit == "Missing")
                            + usize::from(written.contains("Missing"));
                        let argument = if shape == "block" {
                            format!("begin\n identity<Vec<Int>>(xs)\n {call}\n end")
                        } else {
                            call.to_owned()
                        };
                        let earlier_call = if earlier { "renamed<Bool>(true)" } else { "()" };
                        let source = format!(
                            "fn inner<U, effect E>(x: U) -> U effects [stdio]\n x\nend\n\
                         pub fn renamed = inner\n\
                         fn consume{binders}(x: T) -> Int effects [net]\n 0\nend\n\
                         pub fn published = consume\n\
                         fn argument() -> Int effects [fs]\n 42\nend\n\
                         fn identity<U>(x: U) -> U\n x\nend\n\
                         fn keep<U, effect E>(xs: Vec<U>) -> Vec<U> effects [db]\n xs\nend\n\
                         pub fn kept = keep\n\
                         fn wrapper() -> ()\n let local_consumer = published\n let xs = []\n\
                         {earlier_call}\n {consumer}<{written}, {explicit}>({argument})\n\
                         kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                         pub fn caller() -> ()\n wrapper()\nend\n"
                        );
                        let (module, diagnostics) = analyze(&source);
                        assert_parameter_result_rejection(&source, call, &diagnostics);
                        assert_eq!(
                            diagnostics
                                .iter()
                                .filter(|d| d.id == "name.unresolved")
                                .count(),
                            unresolved,
                            "{source}\n{diagnostics:#?}"
                        );
                        // stdio belongs only to the independent, earlier Bool call.
                        let mut effects = TypeEnvironment::from_module(&module)
                            .function("wrapper")
                            .unwrap()
                            .effects
                            .clone();
                        effects.sort();
                        assert_eq!(
                            effects,
                            if earlier {
                                vec!["db", "fs", "stdio"]
                            } else {
                                vec!["db", "fs"]
                            },
                            "{source}\n{diagnostics:#?}"
                        );
                        assert_eq!(
                            diagnostics.len(),
                            3 + usize::from(earlier) + unresolved,
                            "{source}\n{diagnostics:#?}"
                        );
                        let checked = facts(&module, "wrapper");
                        assert_eq!(
                            checked.generic.len(),
                            1 + usize::from(earlier),
                            "{source}\n{diagnostics:#?}"
                        );
                        assert_eq!(
                            checked
                                .generic
                                .values()
                                .any(|i| i.target_name == "inner" && i.result == Type::bool()),
                            earlier
                        );
                        assert!(
                            checked.generic.values().any(|i| i.target_name == "keep"
                                && i.result == Type::vec(Type::string()))
                        );
                        assert!(checked.row_calls.is_empty());
                    }
                }
            }
        }
    }
}

#[test]
fn unresolved_explicit_consumers_do_not_resurrect_rejected_inner_effects() {
    for binders in ["<T>", "<T, effect R>"] {
        for argument in ["1", "argument()"] {
            let source = format!(
                "fn inner<U, effect E>(x: U) -> U effects [stdio]\n x\nend\n\
                 pub fn renamed = inner\n\
                 fn consume{binders}(x: String) -> Int effects [net]\n 0\nend\n\
                 pub fn published = consume\n\
                 fn argument() -> Int effects [fs]\n 1\nend\n\
                 fn wrapper() -> ()\n published<Missing>(renamed<Int>({argument}))\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_parameter_result_rejection(
                &source,
                &format!("renamed<Int>({argument})"),
                &diagnostics,
            );
            assert_eq!(
                diagnostics.len(),
                2 + usize::from(argument == "argument()"),
                "{diagnostics:#?}"
            );
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                if argument == "argument()" {
                    vec!["fs"]
                } else {
                    vec![]
                },
                "{diagnostics:#?}"
            );
            let checked = facts(&module, "wrapper");
            assert!(checked.generic.is_empty());
            assert!(checked.row_calls.is_empty());
        }
    }
}

// A missing ordinary binder and a rejected row solution are not evidence for
// String (or a callback effect bound). Only fixed, independently known types flow.
#[test]
fn unresolved_explicit_consumers_do_not_invent_binder_or_row_context() {
    for parameter in ["T", "Vec<T>", "fn(Int) -> Int effects [...R]"] {
        let producer = if parameter == "T" {
            "fn inner<U, effect E>(x: U) -> U effects [stdio]\n x\nend\n"
        } else if parameter == "Vec<T>" {
            "fn inner<U, effect E>(x: U) -> Vec<U> effects [stdio]\n [x]\nend\n"
        } else {
            "fn callback(x: Int) -> Int effects [stdio]\n x\nend\nfn inner<U, effect E>(x: U) -> fn(Int) -> Int effects [stdio] effects [stdio]\n callback\nend\n"
        };
        let source = format!(
            "{producer}pub fn renamed = inner\n\
             fn consume<T, effect R>(x: {parameter}) -> () effects [net]\n ()\nend\n\
             pub fn published = consume\n\
             fn wrapper() -> ()\n published<Missing>(renamed<Int>(1))\n ()\nend\n\
             pub fn caller() -> ()\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(diagnostics.iter().any(|d| d.id == "name.unresolved"));
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "effect.missing_public")
                .count(),
            1,
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            diagnostics
                .iter()
                .all(|d| !d.message.contains("expected `String`"))
        );
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["stdio"],
            "{diagnostics:#?}"
        );
        let checked = facts(&module, "wrapper");
        assert!(checked.generic.is_empty());
        assert!(checked.row_calls.is_empty());
    }
}

// Target validation rejects a wrong ordinary-list length before parameter
// checking. Do not invent a String constraint which the body never applied.
#[test]
fn invalid_explicit_lists_do_not_invent_parameter_context() {
    for binders in ["<T>", "<T, effect R>"] {
        for consumer in ["consume", "published", "local_consumer"] {
            for (ordinary_list, diagnostic) in [
                ("Int, Bool", "type.type_argument_count"),
                ("Vec<Int, String>", "type.invalid_annotation"),
                ("Absent<Int>::Yes", "name.unresolved"),
            ] {
                let source = format!(
                    "fn inner<U, effect E>(x: U) -> U effects [stdio]\n x\nend\n\
                 pub fn renamed = inner\n\
                 fn consume{binders}(text: String) -> () effects [net]\n ()\nend\n\
                 pub fn published = consume\n\
                 fn wrapper() -> ()\n let local_consumer = published\n\
                 {consumer}<{ordinary_list}>(renamed<Int>(1))\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
                assert!(diagnostics.iter().any(|d| d.id == diagnostic));
                assert!(diagnostics.iter().all(|d| d.id != "type.mismatch"));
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
    }
}
