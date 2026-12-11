use super::*;

const SUPPORT: &str = "fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\n\
    pub fn sink = consume\nfn identity<T>(x: T) -> T\n x\nend\n\
    fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\n\
    pub fn kept = keep\nfn argument() -> () effects [fs]\n ()\nend\n";

fn effects(module: &SurfaceModule, name: &str) -> Vec<String> {
    let mut effects = TypeEnvironment::from_module(module)
        .function(name)
        .unwrap()
        .effects
        .clone();
    effects.sort();
    effects
}

#[test]
fn recursive_function_value_rejection_is_not_joint_argument_admission() {
    for reference in ["recursive", "local", "published"] {
        for consumer in ["consume", "sink"] {
            let source = format!(
                "{SUPPORT}pub fn published = recursive\nfn recursive<T>(x: T) -> T\n\
                 let local = ((published))\n {consumer}<Int>(begin\n\
                 let f: fn(Int) -> Int effects [net] = {reference}\n 1\n end)\n x\nend\n\
                 pub fn caller() -> Int\n recursive<Int>(1)\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "type.polymorphic_recursion");
            assert!(effects(&module, "recursive").is_empty(), "{source}");
            let checked = facts(&module, "recursive");
            assert!(checked.generic.is_empty());
            assert!(checked.generic_values.is_empty());
            assert!(checked.row_calls.is_empty());
        }
    }
}

#[test]
fn recursive_argument_rejection_rolls_back_completion_but_keeps_independent_effects() {
    for reference in ["recursive", "local", "published"] {
        for (annotation, rejection) in [
            (
                "fn(Int) -> Int effects [net, fs, db]",
                Some("type.polymorphic_recursion"),
            ),
            (
                "fn(Int) -> String effects [net, fs, db]",
                Some("type.mismatch"),
            ),
            ("fn(T) -> T effects [net, fs, db]", None),
        ] {
            let source = format!(
                "{SUPPORT}pub fn published = recursive\nfn recursive<T>(x: T) -> T\n\
                 let local = ((published))\n let xs = []\n sink<Int>(begin\n argument()\n\
                 let f: {annotation} = {reference}\n identity<Vec<Int>>(xs)\n 1\n end)\n\
                 kept<String>(xs)\n let fixed: Vec<String> = xs\n x\nend\n\
                 pub fn caller() -> Int\n recursive<Int>(1)\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let errors = diagnostics
                .iter()
                .filter(|d| d.id != "effect.missing_public")
                .collect::<Vec<_>>();
            let checked = facts(&module, "recursive");
            assert!(checked.row_calls.is_empty());
            if let Some(rejection) = rejection {
                assert_eq!(errors.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(errors[0].id, rejection);
                assert_eq!(
                    effects(&module, "recursive"),
                    ["db", "fs"],
                    "{source}\n{diagnostics:#?}"
                );
                assert!(checked.generic_values.is_empty());
                assert_eq!(checked.generic.len(), 1, "{source}");
                let kept = checked.generic.values().next().unwrap();
                assert_eq!(kept.target_name, "keep");
                assert_eq!(kept.params.as_slice(), &[Type::vec(Type::string())]);
                assert_eq!(kept.result, Type::vec(Type::string()));
            } else {
                assert_eq!(errors.len(), 2, "{source}\n{diagnostics:#?}");
                assert!(errors.iter().all(|d| d.id == "type.mismatch"));
                assert_eq!(
                    effects(&module, "recursive"),
                    ["fs", "net"],
                    "{source}\n{diagnostics:#?}"
                );
                assert_eq!(checked.generic_values.len(), 1);
                assert_eq!(checked.generic.len(), 1);
                assert_eq!(
                    checked.generic.values().next().unwrap().target_name,
                    "consume"
                );
            }
            assert_eq!(diagnostics.len(), errors.len() + 2, "{diagnostics:#?}");
        }
    }
}

#[test]
fn explicit_recursive_calls_use_the_same_argument_admission_and_rollback() {
    for joint in [false, true] {
        for reference in ["recursive", "local", "published"] {
            for accepted in [false, true] {
                let type_arg = if accepted { "T" } else { "Int" };
                let value = if accepted { "x" } else { "1" };
                let source = format!(
                    "{SUPPORT}pub fn published = recursive\nfn recursive<T{}>(x: T) -> T\n\
                     let local = ((published))\n let xs = []\n sink<Int>(begin\n argument()\n\
                     {reference}<{type_arg}>({value})\n identity<Vec<Int>>(xs)\n 1\n end)\n\
                     kept<String>(xs)\n let fixed: Vec<String> = xs\n x\nend\n\
                     pub fn caller() -> Int\n recursive<Int>(1)\nend\n",
                    if joint { ", effect R" } else { "" },
                );
                let (module, diagnostics) = analyze(&source);
                let errors = diagnostics
                    .iter()
                    .filter(|d| d.id != "effect.missing_public")
                    .collect::<Vec<_>>();
                let checked = facts(&module, "recursive");
                assert!(checked.generic_values.is_empty());
                assert!(checked.row_calls.is_empty());
                if accepted {
                    assert_eq!(errors.len(), 2, "{source}\n{diagnostics:#?}");
                    assert!(errors.iter().all(|d| d.id == "type.mismatch"));
                    assert_eq!(
                        effects(&module, "recursive"),
                        ["fs", "net"],
                        "{source}\n{diagnostics:#?}"
                    );
                    assert_eq!(
                        checked.generic.len(),
                        if joint || reference == "local" { 2 } else { 1 },
                        "{source}\n{diagnostics:#?}"
                    );
                    assert!(
                        checked
                            .generic
                            .values()
                            .any(|instance| instance.target_name == "consume")
                    );
                    assert_eq!(
                        checked
                            .generic
                            .values()
                            .filter(|instance| instance.target_name == "recursive")
                            .count(),
                        usize::from(joint || reference == "local")
                    );
                } else {
                    assert_eq!(errors.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(errors[0].id, "type.polymorphic_recursion");
                    assert_eq!(
                        effects(&module, "recursive"),
                        ["db", "fs"],
                        "{source}\n{diagnostics:#?}"
                    );
                    assert_eq!(checked.generic.len(), 1);
                    assert_eq!(checked.generic.values().next().unwrap().target_name, "keep");
                }
                assert_eq!(diagnostics.len(), errors.len() + 2, "{diagnostics:#?}");
            }
        }
    }
}

#[test]
fn direct_recursive_callback_selection_checks_caller_rigid_identity() {
    for reference in ["recursive", "local", "published"] {
        for accepted in [false, true] {
            let ty = if accepted { "T" } else { "Int" };
            let value = if accepted { "x" } else { "1" };
            let source = format!(
                "fn take<T, effect E>(f: fn(T) -> T effects [net], x: T) -> () effects [net]\n ()\nend\n\
                 pub fn taken = take\npub fn published = recursive\nfn recursive<T>(x: T) -> T\n\
                 let local = ((published))\n taken<{ty}>({reference}, {value})\n x\nend\n\
                 pub fn caller() -> Int\n recursive<Int>(1)\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(
                diagnostics[0].id,
                if accepted {
                    "effect.missing_public"
                } else {
                    "type.polymorphic_recursion"
                }
            );
            assert_eq!(
                effects(&module, "recursive"),
                if accepted { vec!["net"] } else { vec![] }
            );
            let checked = facts(&module, "recursive");
            assert_eq!(checked.generic.len(), usize::from(accepted));
            assert_eq!(checked.generic_values.len(), usize::from(accepted));
        }
    }
}

#[test]
fn mutual_group_alias_selection_uses_caller_not_callee_binder_identity() {
    for reference in ["recursive", "local", "published"] {
        for accepted in [false, true] {
            let annotation = if accepted { "U" } else { "Int" };
            let source = format!(
                "{SUPPORT}pub fn published = recursive\nfn recursive<T>(x: T) -> T\n peer<T>(x)\nend\n\
                 fn peer<U>(x: U) -> U\n let local = ((published))\n sink<Int>(begin\n\
                 let f: fn({annotation}) -> {annotation} effects [net] = {reference}\n 1\n end)\n x\nend\n\
                 pub fn caller() -> Int\n recursive<Int>(1)\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(
                diagnostics[0].id,
                if accepted {
                    "effect.missing_public"
                } else {
                    "type.polymorphic_recursion"
                }
            );
            assert_eq!(
                effects(&module, "peer"),
                if accepted { vec!["net"] } else { vec![] }
            );
            assert_eq!(
                effects(&module, "recursive"),
                if accepted { vec!["net"] } else { vec![] }
            );
            let checked = facts(&module, "peer");
            assert_eq!(checked.generic_values.len(), usize::from(accepted));
            assert_eq!(checked.generic.len(), usize::from(accepted));
        }
    }
}

#[test]
fn inferred_recursive_calls_cannot_admit_a_changing_instance_or_its_completion() {
    for reference in ["recursive", "local", "published"] {
        for accepted in [false, true] {
            let value = if accepted { "x" } else { "1" };
            let source = format!(
                "{SUPPORT}pub fn published = recursive\nfn recursive<T>(x: T) -> T\n\
                 let local = ((published))\n let xs = []\n sink<Int>(begin\n argument()\n\
                 {reference}({value})\n identity<Vec<Int>>(xs)\n 1\n end)\n\
                 kept<String>(xs)\n let fixed: Vec<String> = xs\n x\nend\n\
                 pub fn caller() -> Int\n recursive<Int>(1)\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let errors = diagnostics
                .iter()
                .filter(|d| d.id != "effect.missing_public")
                .collect::<Vec<_>>();
            let checked = facts(&module, "recursive");
            if accepted {
                assert_eq!(errors.len(), 2, "{source}\n{diagnostics:#?}");
                assert!(errors.iter().all(|d| d.id == "type.mismatch"));
                assert_eq!(
                    effects(&module, "recursive"),
                    ["fs", "net"],
                    "{source}\n{diagnostics:#?}"
                );
                assert_eq!(checked.generic.len(), 2);
                assert!(
                    checked
                        .generic
                        .values()
                        .any(|instance| instance.target_name == "consume")
                );
                assert!(
                    checked
                        .generic
                        .values()
                        .any(|instance| instance.target_name == "recursive")
                );
            } else {
                assert_eq!(errors.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(errors[0].id, "type.polymorphic_recursion");
                assert_eq!(
                    effects(&module, "recursive"),
                    ["db", "fs"],
                    "{source}\n{diagnostics:#?}"
                );
                assert_eq!(checked.generic.len(), 1);
                assert_eq!(checked.generic.values().next().unwrap().target_name, "keep");
            }
            assert_eq!(diagnostics.len(), errors.len() + 2, "{diagnostics:#?}");
        }
    }
}

#[test]
fn recursive_target_rejection_checks_arguments_independently() {
    for reference in ["recursive", "local", "published"] {
        for joint in [false, true] {
            for explicit in ["Missing", "Int"] {
                for block in [false, true] {
                    let argument = if block {
                        "begin\n identity<Vec<Int>>(xs)\n renamed<Int>(argument())\n end"
                    } else {
                        "renamed<Int>(argument())"
                    };
                    let source = format!(
                        "fn inner<T, effect E>(x: T) -> T effects [stdio]\n x\nend\n\
                         pub fn renamed = inner\nfn argument() -> Int effects [fs]\n 1\nend\n\
                         fn identity<U>(x: U) -> U\n x\nend\n\
                         fn keep<U, effect E>(x: Vec<U>) -> Vec<U> effects [db]\n x\nend\n\
                         pub fn kept = keep\npub fn published = recursive\nfn recursive<T{}>(x: String) -> ()\n\
                         let local = ((published))\n let xs = []\n {reference}<{explicit}>({argument})\n\
                         kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                         pub fn caller() -> ()\n recursive<Bool>(\"ok\")\nend\n",
                        if joint { ", effect R" } else { "" },
                    );
                    let (module, diagnostics) = analyze(&source);
                    let errors = diagnostics
                        .iter()
                        .filter(|d| d.id != "effect.missing_public")
                        .collect::<Vec<_>>();
                    assert_eq!(
                        errors.len(),
                        1 + usize::from(explicit == "Missing"),
                        "{source}\n{diagnostics:#?}"
                    );
                    assert!(errors.iter().any(|d| d.id == "type.polymorphic_recursion"));
                    assert!(
                        errors
                            .iter()
                            .all(|d| d.id == "type.polymorphic_recursion"
                                || d.id == "name.unresolved")
                    );
                    assert_eq!(
                        effects(&module, "recursive"),
                        ["db", "fs", "stdio"],
                        "{source}\n{diagnostics:#?}"
                    );
                    let checked = facts(&module, "recursive");
                    assert_eq!(checked.generic.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(checked.generic.values().next().unwrap().target_name, "keep");
                    assert!(checked.row_calls.is_empty());
                }
            }
        }
    }
}

#[test]
fn recursive_handler_operation_uses_its_synthetic_caller_owner_for_admission() {
    for expr in [
        "let f: fn(Int) -> Bool effects [net] = published\n 1",
        "published<Int>(1)\n 1",
        "published(1)\n 1",
    ] {
        let source = format!(
            "{SUPPORT}effect Jump\n get() -> Bool\nend\nhandler jump() for Jump\n\
             get() => begin\n sink<Int>(begin\n {expr}\n end)\n true\n end\nend\n\
             pub fn published = recursive\nfn recursive<T>(x: T) -> Bool\n\
             handle perform Jump::get() with jump()\nend\n\
             pub fn caller() -> Bool\n recursive<Int>(1)\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.polymorphic_recursion");
        assert!(
            effects(&module, "recursive").is_empty(),
            "{source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn unresolved_recursive_handler_target_keeps_independent_invocation_effects() {
    for reference in ["recursive", "published", "local"] {
        for explicit in ["Missing", "Int"] {
            let source = format!(
                "{SUPPORT}fn inner<U, effect E>(x: U) -> U effects [stdio]\n x\nend\n\
                 pub fn renamed = inner\nfn read_argument() -> Int effects [fs]\n 1\nend\n\
                 effect Jump\n get() -> Bool\nend\nhandler jump() for Jump\n\
                 get() => begin\n let local = published\n let xs = []\n\
                 {reference}<{explicit}>(begin\n identity<Vec<Int>>(xs)\n renamed<Int>(read_argument())\n end)\n\
                 kept<String>(xs)\n let fixed: Vec<String> = xs\n true\n end\nend\n\
                 pub fn published = recursive\nfn recursive<T>(text: String) -> Bool\n\
                 handle perform Jump::get() with jump()\nend\n\
                 pub fn caller() -> Bool\n recursive<Bool>(\"ok\")\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let errors = diagnostics
                .iter()
                .filter(|d| d.id != "effect.missing_public")
                .collect::<Vec<_>>();
            // Handler annotation owners are prevalidated; missing-name reporting
            // is separate from the synthetic caller's rigid-group admission.
            assert_eq!(errors.len(), 1, "{source}\n{diagnostics:#?}");
            assert!(errors.iter().any(|d| d.id == "type.polymorphic_recursion"));
            assert!(
                errors
                    .iter()
                    .all(|d| d.id == "type.polymorphic_recursion" || d.id == "name.unresolved")
            );
            assert_eq!(
                effects(&module, "recursive"),
                ["db", "fs", "stdio"],
                "{source}\n{diagnostics:#?}"
            );
        }
    }
}
