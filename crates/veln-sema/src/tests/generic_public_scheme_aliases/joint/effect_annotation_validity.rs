use super::*;

// A pure initializer can widen to any legal effect set, so assignability alone
// cannot establish that an annotation's nominal labels and row tail are valid.
#[test]
fn joint_pure_annotations_validate_effect_labels_and_row_scope() {
    for callee in ["consume", "sink", "local"] {
        for (label, id) in [
            ("ghost::Absent", Some("effect.unknown")),
            ("selected::Hidden", Some("effect.unknown")),
            ("...Unbound", Some("effect.row_unbound")),
            ("selected::Visible", None),
        ] {
            for dependency in [false, true] {
                let source = format!(
                    "use api as selected{}\nfn pure() -> Int\n 1\nend\n\
                     fn consume<T, effect E>(value: T) -> T effects [net]\n value\nend\n\
                     pub fn sink = consume\nfn keep<T, effect E>(value: T) -> T effects [db]\n value\nend\nfn argument() -> () effects [fs]\n ()\nend\n\
                     fn wrapper() -> ()\n let local = ((sink))\n let xs = []\n\
                     {callee}<Int>(begin\n argument()\n let cb: fn() -> Int effects [{label}] = pure\n\
                     identity<Vec<{}>>(xs)\n 1\n end)\n\
                     keep<String>(\"later\")\n let fixed: Vec<String> = xs\n ()\nend\n\
                     fn identity<T>(x: T) -> T\n x\nend\n",
                    if dependency {
                        " from \"dependency/pkg\""
                    } else {
                        ""
                    },
                    if id.is_some() { "Int" } else { "String" },
                );
                let mut module = package_owned_module(&source, "consumer/pkg", "app");
                extend_surface_module(
                    &mut module,
                    package_owned_module(
                        "effect Hidden\n value() -> Int\nend\npub effect Visible\n value() -> Int\nend\n",
                        if dependency {
                            "dependency/pkg"
                        } else {
                            "consumer/pkg"
                        },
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
                }
                let env = TypeEnvironment::from_module(&module);
                let effects = &env.function("wrapper").unwrap().effects;
                // Only the accepted call contributes net; keep and argument
                // contribute db and fs independently of that admission.
                let mut effects = effects.clone();
                effects.sort();
                assert_eq!(
                    effects,
                    if id.is_some() {
                        vec!["db", "fs"]
                    } else {
                        vec!["db", "fs", "net"]
                    },
                    "{source}"
                );
                assert_annotation_instances(&module, &source, id.is_none());
            }
        }
    }
}

#[test]
fn unknown_effect_annotations_keep_argument_diagnostics_and_later_instances() {
    let (module, diagnostics) = analyze(
        "fn pure() -> Int\n 1\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\npub fn caller() -> () effects [net]\n sink<Int>(begin\n absent\n let cb: fn() -> Int effects [ghost::Absent] = pure\n 1\n end)\n let later: String = sink<String>(\"later\")\n ()\nend\n",
    );
    let mut ids = diagnostics
        .iter()
        .map(|d| d.id.as_str())
        .collect::<Vec<_>>();
    ids.sort();
    assert_eq!(ids, ["effect.unknown", "name.unresolved"]);
    let checked = facts(&module, "caller");
    assert_eq!(checked.generic.len(), 1);
    let later = checked.generic.values().next().unwrap();
    assert_eq!(later.params.as_slice(), &[Type::string()]);
    assert_eq!(later.result, Type::string());
}

#[test]
fn local_effect_annotations_accept_the_enclosing_rigid_row() {
    let (_, diagnostics) = analyze(
        "fn pure() -> Int\n 1\nend\nfn consume<T, effect E>(x: T) -> T\n x\nend\npub fn sink = consume\nfn wrapper<effect R>() -> Int effects [...R]\n sink<Int>(begin\n let cb: fn() -> Int effects [...R] = pure\n cb()\n end)\nend\n",
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

fn assert_annotation_instances(module: &SurfaceModule, source: &str, accepted: bool) {
    let checked = facts(module, "wrapper");
    let instances = checked
        .generic
        .values()
        .filter(|i| i.target_name.ends_with("consume"))
        .collect::<Vec<_>>();
    assert_eq!(instances.len(), usize::from(accepted), "{source}");
    let later = checked
        .generic
        .values()
        .find(|i| i.target_name.ends_with("keep"))
        .unwrap();
    assert_eq!(later.params.as_slice(), &[Type::string()]);
    assert_eq!(later.result, Type::string());
}

#[test]
fn explicit_type_arguments_validate_nested_effect_annotations() {
    for callee in ["consume", "sink", "local"] {
        for (label, id) in [
            ("ghost::Absent", Some("effect.unknown")),
            ("selected::Hidden", Some("effect.unknown")),
            ("...Unbound", Some("effect.row_unbound")),
            ("stdio", None),
            ("selected::Visible", None),
        ] {
            for dependency in [false, true] {
                for (ty, value) in [
                    (format!("fn() -> Int effects [{label}]"), "pure"),
                    (
                        format!("{{ cb: fn() -> Int effects [{label}] }}"),
                        "{ cb: pure }",
                    ),
                    (format!("Vec<fn() -> Int effects [{label}]>"), "[pure]"),
                ] {
                    let source = format!(
                        "use api as selected{}\nfn pure() -> Int\n 1\nend\n\
                         fn consume<T, effect E>(value: T) -> T effects [net]\n value\nend\n\
                         pub fn sink = consume\nfn keep<T, effect E>(x: T) -> T effects [db]\n x\nend\nfn argument() -> () effects [fs]\n ()\nend\n\
                         fn wrapper() -> ()\n let local = ((sink))\n\
                         {callee}<{ty}>(begin\n argument()\n {value}\n end)\n\
                         let later: String = keep<String>(\"later\")\n ()\nend\n",
                        if dependency {
                            " from \"dependency/pkg\""
                        } else {
                            ""
                        },
                    );
                    let mut module = package_owned_module(&source, "consumer/pkg", "app");
                    extend_surface_module(
                        &mut module,
                        package_owned_module(
                            "effect Hidden\n value() -> Int\nend\npub effect Visible\n value() -> Int\nend\n",
                            if dependency {
                                "dependency/pkg"
                            } else {
                                "consumer/pkg"
                            },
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
                    }
                    let checked = facts(&module, "wrapper");
                    assert_eq!(
                        checked.generic.len(),
                        if id.is_some() { 1 } else { 2 },
                        "{source}"
                    );
                    assert!(checked.generic.values().any(|i| i.result == Type::string()));
                    let env = TypeEnvironment::from_module(&module);
                    let mut effects = env.function("wrapper").unwrap().effects.clone();
                    effects.sort();
                    assert_eq!(
                        effects,
                        if id.is_some() {
                            vec!["db", "fs"]
                        } else {
                            vec!["db", "fs", "net"]
                        },
                        "{source}"
                    );
                }
            }
        }
    }
}

#[test]
fn explicit_effect_annotations_keep_rigid_rows_and_argument_recovery() {
    let (_, diagnostics) = analyze(
        "fn pure() -> Int\n 1\nend\nfn consume<T, effect E>(x: T) -> T\n x\nend\npub fn sink = consume\nfn wrapper<effect R>() -> () effects [...R]\n let local = ((sink))\n consume<fn() -> Int effects [...R]>(pure)\n sink<fn() -> Int effects [...R]>(pure)\n local<fn() -> Int effects [...R]>(pure)\n ()\nend\n",
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let (module, diagnostics) = analyze(
        "fn pure() -> Int\n 1\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\nfn argument() -> () effects [fs]\n ()\nend\nfn caller() -> ()\n sink<fn() -> Int effects [ghost::Absent]>(begin\n argument()\n absent\n pure\n end)\n let later: String = sink<String>(\"later\")\n ()\nend\n",
    );
    let mut ids = diagnostics
        .iter()
        .map(|d| d.id.as_str())
        .collect::<Vec<_>>();
    ids.sort();
    assert_eq!(ids, ["effect.unknown", "name.unresolved"]);
    let checked = facts(&module, "caller");
    assert_eq!(checked.generic.len(), 1);
    assert_eq!(
        checked.generic.values().next().unwrap().result,
        Type::string()
    );
}
