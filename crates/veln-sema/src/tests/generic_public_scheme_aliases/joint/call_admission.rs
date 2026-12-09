use super::argument_admission::assert_effects;
use super::*;
use veln_diagnostics::JsonValue;

const DECLARATIONS: &str = "fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
    fn argument() -> Int effects [fs]\n 1\nend\n\
    fn callback(x: Int) -> () effects [random]\n ()\nend\n\
    fn identity<T>(x: T) -> T\n x\nend\n\
    fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n";

#[test]
fn unsupported_callees_reject_prefixes_without_losing_independent_effects() {
    for (call, error, accepted) in [
        ("record.cb(argument())", "type.method_call", false),
        ("missing(argument())", "name.unresolved", false),
        ("callback(argument())", "type.mismatch", true),
    ] {
        for initializer in [false, true] {
            let statement = if initializer {
                format!("let ignored = {call}")
            } else {
                call.to_owned()
            };
            let source = format!(
                "{DECLARATIONS}fn wrapper() -> ()\n let xs = []\n let record = {{cb: callback}}\n\
                 sink<Int>(begin\n identity<Vec<Int>>(xs)\n {statement}\n 1\n end)\n\
                 kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let expected: &[&str] = if accepted {
                &["fs", "net", "random"]
            } else {
                &["db", "fs"]
            };
            assert_effects(&module, expected, &source);
            let errors = diagnostics
                .iter()
                .filter(|d| d.id != "effect.missing_public")
                .collect::<Vec<_>>();
            assert_eq!(
                errors.len(),
                if accepted { 2 } else { 1 },
                "{source}\n{diagnostics:#?}"
            );
            assert!(
                errors.iter().all(|d| d.id == error),
                "{source}\n{diagnostics:#?}"
            );
            if !accepted {
                let span = errors[0].span.as_ref().unwrap();
                assert_eq!(
                    &source[span.start.offset..span.end.offset],
                    if error == "type.method_call" {
                        "cb"
                    } else {
                        "missing"
                    }
                );
            }
            let checked = facts(&module, "wrapper");
            assert_eq!(
                checked.generic.values().any(|i| i.target_name == "consume"),
                accepted,
                "{source}"
            );
            let keeps = checked
                .generic
                .values()
                .filter(|i| i.target_name == "keep")
                .collect::<Vec<_>>();
            assert_eq!(keeps.len(), usize::from(!accepted), "{source}");
            if let Some(keep) = keeps.first() {
                assert_eq!(keep.params, [Type::vec(Type::string())]);
            }
            assert!(checked.row_calls.is_empty());
        }
    }
}

fn imported_project(dependency: bool, imports: &str, body: &str, api: &str) -> SurfaceModule {
    let package = if dependency {
        "dependency/pkg"
    } else {
        "consumer/pkg"
    };
    let uses = imports.replace(
        "PACKAGE",
        if dependency {
            " from \"dependency/pkg\""
        } else {
            ""
        },
    );
    let mut module = package_owned_module(
        &format!(
            "{uses}\n{DECLARATIONS}fn wrapper() -> ()\n{body}\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
        ),
        "consumer/pkg",
        "app",
    );
    extend_surface_module(&mut module, package_owned_module(api, package, "library"));
    // A same-spelled declaration in a different package is never the owner.
    extend_surface_module(
        &mut module,
        package_owned_module(
            "pub fn touch() -> () effects [process]\n ()\nend\n",
            "other/pkg",
            "library",
        ),
    );
    module
}

#[test]
fn imported_prefixes_select_the_same_visible_owner_for_all_spellings() {
    let api = "pub fn touch() -> () effects [random]\n ()\nend\npub fn id<T>(x: T) -> T effects [random]\n x\nend\npub fn number() -> Float\n 1.0\nend\n";
    for dependency in [false, true] {
        for (imports, qualifier) in [
            ("use libraryPACKAGE", ""),
            ("use libraryPACKAGE", "library::"),
            ("use library as selectedPACKAGE", "selected::"),
            ("use library as selectedPACKAGE", "library::"),
        ] {
            for prefix in [format!("{qualifier}touch()"), format!("{qualifier}id(1)")] {
                let body = format!(" sink<Int>(begin\n {prefix}\n 1\n end)");
                let module = imported_project(dependency, imports, &body, api);
                let diagnostics = analyze_surface_module(&module);
                assert_effects(&module, &["net", "random"], &body);
                assert_eq!(diagnostics.len(), 2, "{imports}\n{body}\n{diagnostics:#?}");
                assert!(
                    diagnostics.iter().all(|d| d.id == "effect.missing_public"),
                    "{diagnostics:#?}"
                );
                let checked = facts(&module, "wrapper");
                assert!(
                    checked
                        .generic
                        .values()
                        .any(|i| i.target_name == "consumer/pkg::app::consume")
                );
                let identities = checked
                    .generic
                    .values()
                    .filter(|i| i.target_name.ends_with("::id"))
                    .collect::<Vec<_>>();
                if prefix.contains("id") {
                    assert_eq!(identities.len(), 1, "{prefix}");
                    let owner = if dependency {
                        "dependency/pkg::library::id"
                    } else {
                        "consumer/pkg::library::id"
                    };
                    assert_eq!(identities[0].target_name, owner);
                    assert_eq!(identities[0].params, [Type::int()]);
                }
                // Independent result lookup uses the same owner as admission.
                let numeric = imported_project(
                    dependency,
                    imports,
                    &format!(
                        " sink<Int>(begin\n let value = identity(1) + (-{qualifier}number())\n 1\n end)"
                    ),
                    api,
                );
                let diagnostics = analyze_surface_module(&numeric);
                assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "type.mismatch");
                assert_effects(&numeric, &[], imports);
            }
        }
    }
}

#[test]
fn refused_imports_do_not_fall_back_to_a_private_return_shape() {
    let api = "fn hidden(x: Int) -> Float effects [random]\n 1.0\nend\npub fn touch(x: Int) -> Float effects [random]\n 1.0\nend\n";
    for dependency in [false, true] {
        for (setup, call, ambiguous) in [
            ("", "library::hidden(argument())", false),
            ("", "library::missing(argument())", false),
            ("let touch = 0", "touch(argument())", false),
            ("", "touch(argument())", true),
            ("", "int_to_string(argument())", true),
        ] {
            let imports = if ambiguous {
                "use libraryPACKAGE\nuse secondPACKAGE"
            } else {
                "use libraryPACKAGE"
            };
            let body = format!(
                " let xs = []\n {setup}\n sink<Int>(begin\n identity<Vec<Int>>(xs)\n {call}\n 1\n end)\n kept<String>(xs)\n let fixed: Vec<String> = xs"
            );
            let api = format!("{api}pub fn int_to_string(x: Int) -> String\n \"text\"\nend\n");
            let mut module = imported_project(dependency, imports, &body, &api);
            if ambiguous {
                extend_surface_module(
                    &mut module,
                    package_owned_module(
                        "pub fn touch(x: Int) -> Float effects [process]\n 1.0\nend\npub fn int_to_string(x: Int) -> String\n \"text\"\nend\n",
                        if dependency {
                            "dependency/pkg"
                        } else {
                            "consumer/pkg"
                        },
                        "second",
                    ),
                );
            }
            let diagnostics = analyze_surface_module(&module);
            assert_effects(&module, &["db", "fs"], &body);
            let errors = diagnostics
                .iter()
                .filter(|d| d.id != "effect.missing_public")
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{body}\n{diagnostics:#?}");
            if ambiguous {
                assert_eq!(errors[0].id, "name.ambiguous");
                let span = errors[0].span.as_ref().unwrap();
                assert_eq!(span.file.as_str(), "app.veln");
                assert!(errors[0].related.len() >= 2);
                assert!(
                    errors[0]
                        .related
                        .iter()
                        .all(|note| matches!(note, JsonValue::Object(fields) if fields.iter().any(|(key, value)| key == "kind" && value == &JsonValue::string("import_candidate"))))
                );
            } else {
                assert_ne!(errors[0].id, "type.mismatch", "{diagnostics:#?}");
            }
            let checked = facts(&module, "wrapper");
            assert!(
                !checked
                    .generic
                    .values()
                    .any(|i| i.target_name.ends_with("::consume")),
                "{body}"
            );
            let keep = checked
                .generic
                .values()
                .find(|i| i.target_name.ends_with("::keep"))
                .unwrap();
            assert_eq!(keep.params, [Type::vec(Type::string())]);
        }
    }
}

#[test]
fn companion_prefix_calls_keep_exact_private_access() {
    for (file, owner, accepted) in [
        ("library.test.veln", "library__test_companion", true),
        ("other.test.veln", "other__test_companion", false),
    ] {
        let source = format!(
            "use library\n{DECLARATIONS}fn wrapper() -> ()\n sink<Int>(begin\n library::hidden(argument())\n 1\n end)\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
        );
        let module = merged_modules_with_identities(vec![
            (owner, SourceFile::new(file, &source)),
            (
                "library",
                SourceFile::new(
                    "library.veln",
                    "fn hidden(x: Int) -> Int effects [random]\n x\nend\n",
                ),
            ),
        ]);
        let diagnostics = analyze_surface_module(&module);
        assert_effects(
            &module,
            if accepted {
                &["fs", "net", "random"]
            } else {
                &["fs"]
            },
            &source,
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "name.unresolved")
                .count(),
            usize::from(!accepted),
            "{diagnostics:#?}"
        );
        assert_eq!(
            facts(&module, "wrapper")
                .generic
                .values()
                .any(|i| i.target_name.ends_with("::consume") || i.target_name == "consume"),
            accepted,
            "{diagnostics:#?}\n{:?}",
            facts(&module, "wrapper")
                .generic
                .values()
                .map(|i| &i.target_name)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn unsupported_callees_keep_base_effects_and_independent_argument_diagnostics() {
    for (call, errors, effects) in [
        (
            "receiver().cb(argument())",
            vec!["type.method_call"],
            vec!["db", "fs", "time"],
        ),
        (
            "record.cb(missing(argument()))",
            vec!["name.unresolved", "type.method_call"],
            vec!["db", "fs"],
        ),
    ] {
        let source = format!(
            "{DECLARATIONS}fn receiver() -> Int effects [time]\n 1\nend\n\
            fn wrapper() -> ()\n let xs = []\n let record = {{cb: callback}}\n\
            sink<Int>(begin\n identity<Vec<Int>>(xs)\n {call}\n 1\n end)\n\
            kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_effects(&module, &effects, &source);
        let actual = diagnostics
            .iter()
            .filter(|d| d.id != "effect.missing_public")
            .map(|d| d.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(actual, errors, "{diagnostics:#?}");
        let checked = facts(&module, "wrapper");
        assert!(!checked.generic.values().any(|i| i.target_name == "consume"));
        let keep = checked
            .generic
            .values()
            .find(|i| i.target_name == "keep")
            .unwrap();
        assert_eq!(keep.params, [Type::vec(Type::string())]);
    }
}

#[test]
fn legitimate_prelude_and_shadowed_calls_still_admit_the_outer_instance() {
    for (declarations, setup, call, effects) in [
        ("", "", "int_to_string(argument())", vec!["fs", "net"]),
        (
            "",
            "",
            "prelude::int_to_string(argument())",
            vec!["fs", "net"],
        ),
        (
            "fn int_to_string(x: Int) -> String effects [random]\n \"local\"\nend\n",
            "",
            "int_to_string(argument())",
            vec!["fs", "net", "random"],
        ),
        (
            "fn convert(x: Int) -> String effects [random]\n \"local\"\nend\n",
            "let int_to_string = convert",
            "int_to_string(argument())",
            vec!["fs", "net", "random"],
        ),
    ] {
        let source = format!(
            "{DECLARATIONS}{declarations}fn wrapper() -> ()\n let xs = []\n {setup}\n sink<Int>(begin\n identity<Vec<Int>>(xs)\n {call}\n 1\n end)\n let fixed: Vec<Int> = xs\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(
            diagnostics.iter().all(|d| d.id == "effect.missing_public"),
            "{source}\n{diagnostics:#?}"
        );
        assert_effects(&module, &effects, &source);
        let checked = facts(&module, "wrapper");
        assert!(
            checked.generic.values().any(|i| i.target_name == "consume"),
            "{source}"
        );
        let consume = checked
            .generic
            .values()
            .find(|i| i.target_name == "consume")
            .unwrap();
        assert_eq!(consume.params, [Type::int()]);
    }
}
