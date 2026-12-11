use super::*;

pub(super) const DECLARATIONS: &str = "pub effect Ask\n value() -> Int\nend\npub effect Other\n value() -> Int\nend\npub fn ask() -> Int effects [Ask]\n 1\nend\nfn consume<T, effect E>(x: T) -> T effects [stdio]\n x\nend\npub fn sink = consume\n";

// Annotation presence must not change nominal effect identity or whether the
// enclosing instance contributes its concrete invocation effects.
#[test]
fn joint_nominal_annotations_preserve_accepted_instances_and_wrapper_effects() {
    for callee in ["consume", "sink", "local"] {
        for annotated in [false, true] {
            for declared in [false, true] {
                let annotation = if annotated {
                    ": fn() -> Int effects [Ask]"
                } else {
                    ""
                };
                let source = format!(
                    "{DECLARATIONS}fn wrapper() -> Int\n let local = ((sink))\n {callee}<Int>(begin\n let cb{annotation} = ask\n cb()\n end)\nend\npub fn caller() -> Int effects [Ask{}]\n wrapper()\nend\n",
                    if declared { ", stdio" } else { "" },
                );
                let module = merged_modules_with_identities(vec![(
                    "main",
                    SourceFile::new("main.veln", &source),
                )]);
                assert_nominal_invocation(&module, "consume", "main::Ask", declared, &source);
            }
        }
    }
}

#[test]
fn joint_nominal_annotations_resolve_imported_and_dependency_effect_owners() {
    for dependency in [false, true] {
        for callee in ["selected::sink", "local"] {
            let package = if dependency {
                "dependency/pkg"
            } else {
                "consumer/pkg"
            };
            let source = format!(
                "use api as selected{}\neffect Ask\n value() -> String\nend\nfn wrapper() -> Int\n let local = ((selected::sink))\n {callee}<Int>(begin\n let cb: fn() -> Int effects [selected::Ask] = selected::ask\n cb()\n end)\nend\npub fn caller() -> Int effects [selected::Ask]\n wrapper()\nend\n",
                if dependency {
                    " from \"dependency/pkg\""
                } else {
                    ""
                },
            );
            let mut module = package_owned_module(&source, "consumer/pkg", "app");
            extend_surface_module(
                &mut module,
                package_owned_module(DECLARATIONS, package, "api"),
            );
            assert_nominal_invocation(
                &module,
                &format!("{package}::api::consume"),
                &format!("{package}::api::Ask"),
                false,
                &source,
            );
        }
    }
}

pub(super) fn assert_nominal_invocation(
    module: &SurfaceModule,
    target: &str,
    effect: &str,
    declared: bool,
    source: &str,
) {
    let diagnostics = analyze_surface_module(module);
    assert_eq!(
        diagnostics.len(),
        usize::from(!declared),
        "{source}\n{diagnostics:#?}"
    );
    if !declared {
        assert_eq!(
            diagnostics[0].id, "effect.missing_public",
            "{source}\n{diagnostics:#?}"
        );
        assert!(diagnostics[0].message.contains("`stdio`"));
    }
    let env = TypeEnvironment::from_module(module);
    let mut effects = env
        .function_for(
            module
                .functions
                .iter()
                .find(|f| f.name.as_deref() == Some("wrapper"))
                .unwrap(),
        )
        .unwrap()
        .effects
        .clone();
    effects.sort();
    let mut expected = vec![effect.to_owned(), "stdio".into()];
    expected.sort();
    assert_eq!(effects, expected, "{source}");
    let checked = facts(module, "wrapper");
    let instance = checked
        .generic
        .values()
        .find(|i| i.target_name == target)
        .unwrap_or_else(|| {
            panic!(
                "{source}\nexpected {target}; targets: {:?}",
                checked
                    .generic
                    .values()
                    .map(|i| &i.target_name)
                    .collect::<Vec<_>>()
            )
        });
    assert_eq!(instance.params.as_slice(), &[Type::int()]);
    assert_eq!(instance.result, Type::int());
    if declared {
        let lowered = lower_checked_surface_module(module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        assert!(lowered.core.is_some() && lowered.ir.is_some());
    }
}

#[test]
fn joint_nominal_annotation_rejection_does_not_admit_an_invocation() {
    for callee in ["consume", "sink", "local"] {
        let source = format!(
            "{DECLARATIONS}fn wrapper() -> Int\n let local = ((sink))\n {callee}<Int>(begin\n let cb: fn() -> Int effects [Other] = ask\n cb()\n end)\nend\npub fn caller() -> Int effects [Other]\n wrapper()\nend\n",
        );
        let module =
            merged_modules_with_identities(vec![("main", SourceFile::new("main.veln", &source))]);
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
        let environment = TypeEnvironment::from_module(&module);
        assert!(
            !environment
                .function("wrapper")
                .unwrap()
                .effects
                .iter()
                .any(|e| e == "stdio")
        );
        assert!(
            !facts(&module, "wrapper")
                .generic
                .values()
                .any(|i| i.target_name == "consume")
        );
    }
    for imports in [
        "use api as selected",
        "use api as selected\nuse api as selected",
    ] {
        let source = format!(
            "{imports}\nfn wrapper() -> Int\n selected::sink<Int>(begin\n let cb: fn() -> Int effects [selected::Ask] = selected::ask\n cb()\n end)\nend\n"
        );
        let module = merged_modules_with_identities(vec![
            ("app", SourceFile::new("app.veln", &source)),
            (
                "api",
                SourceFile::new(
                    "api.veln",
                    DECLARATIONS.replacen("pub effect Ask", "effect Ask", 1),
                ),
            ),
        ]);
        let diagnostics = analyze_surface_module(&module);
        assert!(!diagnostics.is_empty(), "{source}");
        assert!(
            !TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects
                .iter()
                .any(|e| e == "stdio")
        );
        assert!(
            !facts(&module, "wrapper")
                .generic
                .values()
                .any(|i| i.target_name == "consume")
        );
    }
}
