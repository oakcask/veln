use super::*;

const CONSUME: &str = "fn consume<T, effect E>(value: T) -> T effects [stdio]\n stdio::println(\"called\")\n value\nend\npub fn sink = consume\n";

// These calls exercise compiler annotation admission, not channel behavior.
// The host evaluation's concurrency effect survives a rejected annotation;
// the enclosing joint instance's stdio is published only on acceptance.
#[test]
fn typed_call_annotation_diagnostics_agree_with_enclosing_admission() {
    for (declaration, ty, id, token) in [
        (
            "",
            "fn() -> Int effects [Missing]",
            Some("effect.unknown"),
            "Missing",
        ),
        (
            "",
            "fn() -> Int effects [...E]",
            Some("effect.row_unbound"),
            "...E",
        ),
        ("", "Missing", Some("name.unresolved"), "Missing"),
        ("", "Int", None, ""),
        (
            "effect Missing\n value() -> Int\nend\n",
            "fn() -> Int effects [Missing]",
            None,
            "",
        ),
    ] {
        for declared_stdio in [false, true] {
            let source = format!(
                "{declaration}{CONSUME}pub fn caller() -> Int effects [concurrency{}]\n sink<Int>(begin\n channel::bounded<{ty}>(1)\n 42\n end)\nend\n",
                if declared_stdio { ", stdio" } else { "" },
            );
            let (module, diagnostics) = analyze(&source);
            let accepted = id.is_none();
            assert_eq!(
                diagnostics.len(),
                usize::from(id.is_some() || !declared_stdio),
                "{source}\n{diagnostics:#?}"
            );
            if let Some(id) = id {
                assert_eq!(diagnostics[0].id, id, "{source}\n{diagnostics:#?}");
                let span = diagnostics[0].span.as_ref().unwrap();
                assert_eq!(&source[span.start.offset..span.end.offset], token);
                assert_eq!(span.start.offset, source.rfind(token).unwrap());
            } else if !declared_stdio {
                assert_eq!(diagnostics[0].id, "effect.missing_public");
                assert!(diagnostics[0].message.contains("`stdio`"));
            } else {
                let lowered = lower_checked_surface_module(&module);
                assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
                assert!(lowered.core.is_some());
                assert!(lowered.ir.is_some());
            }
            assert_eq!(
                facts(&module, "caller").generic.len(),
                usize::from(accepted),
                "{source}"
            );
        }
    }
}

#[test]
fn typed_call_annotations_preserve_evaluation_effects_and_rollback_local_completion() {
    for callee in ["consume", "sink", "local"] {
        for (ty, id) in [
            ("fn() -> Int effects [Missing]", Some("effect.unknown")),
            ("fn() -> Int effects [...E]", Some("effect.row_unbound")),
            ("Missing", Some("name.unresolved")),
            ("Int", None),
        ] {
            for initializer in [false, true] {
                let later = if id.is_some() { "String" } else { "Int" };
                let source = format!(
                    "fn consume<T, effect E>(value: Vec<T>) -> () effects [stdio]\n ()\nend\n\
                     pub fn sink = consume\nfn keep<T, effect E>(value: Vec<T>) -> Vec<T>\n value\nend\n\
                     pub fn kept = keep\nfn capacity() -> Int effects [fs]\n 1\nend\n\
                     fn wrapper() -> ()\n let local = ((sink))\n let xs = []\n\
                     {callee}<Int>(begin\n {}channel::bounded<{ty}>(capacity())\n xs\n end)\n\
                     kept<{later}>(xs)\n let fixed: Vec<{later}> = xs\n ()\nend\n\
                     pub fn caller() -> () effects [concurrency, fs{}]\n wrapper()\nend\n",
                    if initializer { "let channel = " } else { "" },
                    if id.is_none() { ", stdio" } else { "" },
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(
                    diagnostics.len(),
                    usize::from(id.is_some()),
                    "{source}\n{diagnostics:#?}"
                );
                if let Some(id) = id {
                    assert_eq!(diagnostics[0].id, id, "{source}\n{diagnostics:#?}");
                }
                let environment = TypeEnvironment::from_module(&module);
                let mut effects = environment.function("wrapper").unwrap().effects.clone();
                effects.sort();
                assert_eq!(
                    effects,
                    if id.is_some() {
                        vec!["concurrency", "fs"]
                    } else {
                        vec!["concurrency", "fs", "stdio"]
                    },
                    "{source}"
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(
                    checked.generic.len(),
                    1 + usize::from(id.is_none()),
                    "{source}"
                );
                let kept = checked
                    .generic
                    .values()
                    .find(|i| i.target_name == "keep")
                    .unwrap();
                let ty = Type::vec(if id.is_some() {
                    Type::string()
                } else {
                    Type::int()
                });
                assert_eq!(
                    kept.params.as_slice(),
                    std::slice::from_ref(&ty),
                    "{source}"
                );
                assert_eq!(kept.result, ty, "{source}");
                assert!(
                    checked
                        .generic
                        .values()
                        .all(|i| i.params == [kept.result.clone()]),
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn typed_call_annotations_resolve_effects_and_rigid_rows_in_the_caller_owner() {
    for dependency in [false, true] {
        for (label, id) in [
            ("ghost :: Absent", Some("effect.unknown")),
            ("selected :: Hidden", Some("effect.unknown")),
            ("...E", Some("effect.row_unbound")),
            ("Local", None),
            ("selected :: Visible", None),
            ("...R", None),
        ] {
            let source = format!(
                "use api as selected{}\npub effect Local\n value() -> Int\nend\n\
                 fn wrapper<effect R>() -> Int effects [concurrency, stdio, ...R]\n\
                 let local = selected::sink\n local<Int>(begin\n\
                 channel::bounded<{{cb: Vec<fn() -> Int effects [{label}]>}}>(1)\n 42\n end)\nend\n",
                if dependency {
                    " from \"dependency/pkg\""
                } else {
                    ""
                },
            );
            let package = if dependency {
                "dependency/pkg"
            } else {
                "consumer/pkg"
            };
            let mut module = package_owned_module(&source, "consumer/pkg", "app");
            extend_surface_module(
                &mut module,
                package_owned_module(
                    &format!(
                        "effect Hidden\n value() -> Int\nend\npub effect Visible\n value() -> Int\nend\n{CONSUME}"
                    ),
                    package,
                    "api",
                ),
            );
            let diagnostics = analyze_surface_module(&module);
            assert_eq!(
                diagnostics.len(),
                usize::from(id.is_some()),
                "{source}\n{diagnostics:#?}"
            );
            if let Some(id) = id {
                assert_eq!(diagnostics[0].id, id, "{source}\n{diagnostics:#?}");
                let span = diagnostics[0].span.as_ref().unwrap();
                assert_eq!(&source[span.start.offset..span.end.offset], label);
                assert_eq!(span.start.offset, source.rfind(label).unwrap());
            }
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), usize::from(id.is_none()), "{source}");
            if let Some(instance) = checked.generic.values().next() {
                assert_eq!(instance.target_name, format!("{package}::api::consume"));
                assert_eq!(instance.params, [Type::int()]);
                assert_eq!(instance.result, Type::int());
            }
        }
    }
}

#[test]
fn typed_call_annotations_diagnose_each_nested_effect_entry_once() {
    let source = format!(
        "{CONSUME}fn wrapper() -> Int\n sink<Int>(begin\n\
         channel::bounded<fn(fn() -> Int effects [Missing]) -> Int effects [...E]>(1)\n\
         42\n end)\nend\n",
    );
    let (module, diagnostics) = analyze(&source);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    for (id, token) in [
        ("effect.unknown", "Missing"),
        ("effect.row_unbound", "...E"),
    ] {
        let diagnostic = diagnostics.iter().find(|d| d.id == id).unwrap();
        let span = diagnostic.span.as_ref().unwrap();
        assert_eq!(&source[span.start.offset..span.end.offset], token);
        assert_eq!(span.start.offset, source.find(token).unwrap());
    }
    assert!(facts(&module, "wrapper").generic.is_empty());
    assert_eq!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects,
        ["concurrency"]
    );
}
