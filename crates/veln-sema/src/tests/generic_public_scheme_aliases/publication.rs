use super::*;

const STATE: &str = "pub type State\n pub Visible\n Hidden\nend\n";

fn publication_project(dependency: bool, api: &str, calls: &str) -> SurfaceModule {
    let app = format!("fn caller() -> ()\n{calls} ()\nend\n");
    let facade = "use api\npub fn exported = api::chained\n";
    if !dependency {
        return merged_modules_with_identities(vec![
            (
                "app",
                SourceFile::new("app.veln", format!("use facade as selected\n{app}")),
            ),
            ("facade", SourceFile::new("facade.veln", facade)),
            ("api", SourceFile::new("api.veln", api)),
        ]);
    }
    let mut module = package_owned_module(
        &format!("use facade as selected from \"dependency/pkg\"\n{app}"),
        "consumer/pkg",
        "app",
    );
    extend_surface_module(
        &mut module,
        package_owned_module(facade, "dependency/pkg", "facade"),
    );
    extend_surface_module(
        &mut module,
        package_owned_module(api, "dependency/pkg", "api"),
    );
    module
}

#[test]
fn generic_public_scheme_aliases_validate_private_terminal_publication() {
    for signature in [
        "fn original<T>(value: T) -> State::Hidden\n Hidden\nend\n",
        "fn original<T>(value: State::Hidden, other: T) -> T\n other\nend\n",
        "fn original<T>(callback: fn(State::Hidden) -> T) -> T\n callback(Hidden)\nend\n",
        "fn original<T>(value: T) -> {nested: Vec<State::Hidden>, other: T}\n {nested: [Hidden], other: value}\nend\n",
    ].into_iter().flat_map(|signature| [signature.to_owned(), signature.replace("<T>", "<T, effect E>")]) {
        for dependency in [false, true] {
            let api = format!(
                "{STATE}{signature}pub fn direct = original\npub fn chained = direct\npub fn good = identity\nfn identity<T>(value: T) -> T\n value\nend\n"
            );
            let module = publication_project(dependency, &api, "");
            let diagnostics = analyze_surface_module(&module);
            let exposures = diagnostics
                .iter()
                .filter(|d| d.id == "type.variant_refinement_private")
                .collect::<Vec<_>>();
            assert!(!exposures.is_empty(), "{signature}: {diagnostics:#?}");
            assert!(
                exposures.iter().any(|d| d
                    .span
                    .as_ref()
                    .is_some_and(|s| s.file.as_str() == "api.veln")
                    && format!("{:?}", d.related).contains("function_alias")),
                "{diagnostics:#?}"
            );
            assert!(
                !diagnostics.iter().any(|d| d.id == "name.unresolved"),
                "{diagnostics:#?}"
            );
            let env = TypeEnvironment::from_module(&module);
            for name in ["direct", "chained", "exported"] {
                assert!(env.function(name).is_none(), "{signature}: {name}");
            }
            assert!(env.function("good").is_some());
            let original = env.function("original").unwrap();
            assert!(!matches!(original.return_type, Type::Unknown));
            let lowered = lower_checked_surface_module(&module);
            assert!(lowered.core.is_none());
            assert!(lowered.ir.is_none());
            for name in ["direct", "chained", "exported"] {
                let unpublished = lowered
                    .unpublished_declarations
                    .iter()
                    .find(|d| d.name == name)
                    .unwrap();
                assert!(
                    !unpublished.causal_diagnostics.is_empty(),
                    "{unpublished:#?}"
                );
            }
        }
    }
}

#[test]
fn generic_public_scheme_aliases_keep_private_refinements_local_and_legal_exports_reusable() {
    let local =
        "fn local() -> ()\n let a = hidden<Int>(1)\n let b = hidden<String>(\"s\")\n ()\nend\n";
    for dependency in [false, true] {
        let api = format!(
            "{}fn original<T>(value: T) -> T\n value\nend\npub fn direct = original\npub fn chained = direct\n",
            if dependency {
                String::new()
            } else {
                format!("{STATE}fn hidden<T>(value: T) -> State::Hidden\n Hidden\nend\n{local}")
            }
        );
        let module = publication_project(
            dependency,
            &api,
            " let a = selected::exported<Int>(1)\n let fixed: fn(Int) -> Int = selected::exported\n let b = selected::exported<String>(\"s\")\n",
        );
        let diagnostics = analyze_surface_module(&module);
        assert!(
            diagnostics.is_empty(),
            "dependency={dependency}: {diagnostics:#?}"
        );
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.core.is_some());
        assert!(lowered.ir.is_some());
    }
}

#[test]
fn generic_public_scheme_aliases_block_calls_and_selected_values_from_invalid_exports() {
    let module = publication_project(
        true,
        &format!(
            "{STATE}fn original<T>(value: T) -> State::Hidden\n Hidden\nend\npub fn direct = original\npub fn chained = direct\n"
        ),
        " let a = selected::exported(1)\n let b = selected::exported(\"s\")\n let f: fn(Int) -> () = selected::exported\n",
    );
    let env = TypeEnvironment::from_module(&module);
    assert!(
        env.function_path_in_owner(
            &["selected".into(), "exported".into()],
            Some("consumer/pkg::app"),
            Some("consumer/pkg")
        )
        .is_none()
    );
    let checked = facts(&module, "caller");
    assert!(checked.generic.is_empty());
    assert!(checked.generic_values.is_empty());
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.core.is_none());
    assert!(lowered.ir.is_none());
}

#[test]
fn generic_public_scheme_aliases_cannot_publish_private_quarantined_type_dependencies() {
    for dependency in [false, true] {
        let module = publication_project(
            dependency,
            &format!(
                "{STATE}pub type Broken\n pub Broken(hidden: State::Hidden)\nend\nfn original<T>(value: Broken, other: T) -> T\n other\nend\npub fn direct = original\npub fn chained = direct\n"
            ),
            "",
        );
        let env = TypeEnvironment::from_module(&module);
        assert!(env.function("original").is_some());
        for name in ["direct", "chained", "exported"] {
            assert!(env.function(name).is_none(), "{name}");
        }
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.core.is_none());
        assert!(lowered.ir.is_none());
        for name in ["direct", "chained", "exported"] {
            let unpublished = lowered
                .unpublished_declarations
                .iter()
                .find(|d| d.name == name)
                .unwrap();
            assert!(
                !unpublished.causal_diagnostics.is_empty(),
                "{unpublished:#?}"
            );
        }
    }
}

#[test]
fn generic_public_scheme_aliases_check_the_same_nested_exposures_as_public_declarations() {
    let private = "type Secret\n Hidden\nend\nfn original<T>(callback: fn({value: Vec<Secret::Hidden>}) -> T) -> T\n callback({value: [Hidden]})\nend\npub fn exported = original\n";
    let mut exposure_paths = Vec::new();
    for source in [
        private.to_string(),
        private.replace("fn original", "pub fn original"),
    ] {
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        let diagnostics = analyze_surface_module(&module);
        let exposure = diagnostics
            .iter()
            .find(|d| d.id == "type.variant_refinement_private")
            .unwrap();
        assert!(
            exposure.message.contains("private type `Secret`"),
            "{exposure:#?}"
        );
        exposure_paths.push(format!("{:?}", exposure.details));
        assert!(
            TypeEnvironment::from_module(&module)
                .function("exported")
                .is_none()
        );
    }
    assert_eq!(exposure_paths[0], exposure_paths[1]);
}

#[test]
fn generic_public_scheme_aliases_private_publication_failure_propagates_with_bounded_work() {
    let work = [32, 64, 128].map(|count| {
        let mut source =
            format!("{STATE}fn original<T>(value: T) -> State::Hidden\n Hidden\nend\n");
        for index in 0..count {
            let target = if index + 1 == count {
                "original".into()
            } else {
                format!("alias{}", index + 1)
            };
            source.push_str(&format!("pub fn alias{index} = {target}\n"));
        }
        let parsed = parse(&SourceFile::new("api.veln", source));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        crate::pipeline::reset_publication_propagation_work();
        let start = std::time::Instant::now();
        let lowered = lower_checked_surface_module(&module);
        let work = crate::pipeline::publication_propagation_work();
        eprintln!(
            "private publication chain n={count}: lower_checked={:?} work={work:?}",
            start.elapsed()
        );
        assert_eq!(
            lowered
                .diagnostics
                .iter()
                .filter(|d| d.id == "type.variant_refinement_private")
                .count(),
            1
        );
        assert_eq!(lowered.unpublished_declarations.len(), count);
        assert!(
            lowered
                .unpublished_declarations
                .iter()
                .all(|d| d.causal_diagnostics.len() == 1)
        );
        assert!(lowered.core.is_none());
        assert!(lowered.ir.is_none());
        work.admitted_cause_pairs
    });
    assert_eq!(work[1] - work[0], 32);
    assert_eq!(work[2] - work[1], 64);
}

#[test]
fn generic_public_scheme_aliases_publication_keeps_same_named_package_owners_separate() {
    let mut module = package_owned_module(
        "use facade as selected from \"dependency/pkg\"\nuse api as other from \"other/pkg\"\nfn caller() -> ()\n let good = other::chained(1)\n let later = other::chained(\"s\")\n ()\nend\n",
        "consumer/pkg",
        "app",
    );
    extend_surface_module(
        &mut module,
        package_owned_module(
            "use api\npub fn exported = api::chained\n",
            "dependency/pkg",
            "facade",
        ),
    );
    extend_surface_module(
        &mut module,
        package_owned_module(
            &format!(
                "{STATE}fn original<T>(value: State::Hidden, other: T) -> T\n other\nend\npub fn direct = original\npub fn chained = direct\n"
            ),
            "dependency/pkg",
            "api",
        ),
    );
    extend_surface_module(
        &mut module,
        package_owned_module(
            "pub fn direct = original\npub fn chained = direct\nfn original<T>(value: T) -> T\n value\nend\n",
            "other/pkg",
            "api",
        ),
    );
    let diagnostics = analyze_surface_module(&module);
    let exposures = diagnostics
        .iter()
        .filter(|d| d.id == "type.variant_refinement_private")
        .collect::<Vec<_>>();
    assert_eq!(exposures.len(), 1, "{diagnostics:#?}");
    assert!(
        exposures[0]
            .message
            .contains("dependency/pkg::api::State::Hidden")
    );
    let env = TypeEnvironment::from_module(&module);
    assert!(
        env.function_path_in_owner(
            &["selected".into(), "exported".into()],
            Some("consumer/pkg::app"),
            Some("consumer/pkg")
        )
        .is_none()
    );
    let calls = facts(&module, "caller");
    assert_eq!(calls.generic.len(), 2);
    assert!(
        calls
            .generic
            .values()
            .all(|i| i.target_name == "other/pkg::api::original")
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.core.is_none());
    assert!(lowered.ir.is_none());
    for name in ["direct", "chained", "exported"] {
        let unpublished = lowered
            .unpublished_declarations
            .iter()
            .filter(|d| d.name == name)
            .collect::<Vec<_>>();
        assert_eq!(unpublished.len(), 1, "{unpublished:#?}");
        assert_eq!(unpublished[0].causal_diagnostics.len(), 1);
        assert_eq!(
            unpublished[0].causal_diagnostics[0].span,
            exposures[0].span.clone().unwrap()
        );
    }
}

fn renamed_import_publication_project() -> SurfaceModule {
    let mut module = package_owned_module(
        &format!(
            "use api as rejected from \"dependency/pkg\"\nuse api as accepted from \"other/pkg\"\n{local_state}fn original<T>(value: T) -> LocalState::Hidden\n Hidden\nend\npub fn direct = original\npub fn local = direct\npub fn imported = rejected::direct\npub fn forwarded = imported\npub fn good = accepted::direct\nfn caller() -> ()\n let number: Int = good(1)\n let text: String = good(\"s\")\n ()\nend\n",
            local_state = STATE.replace("State", "LocalState")
        ),
        "consumer/pkg",
        "app",
    );
    for (package, source) in [
        (
            "dependency/pkg",
            format!(
                "{STATE}fn original<T>(value: T) -> State::Hidden\n Hidden\nend\npub fn direct = original\n"
            ),
        ),
        (
            "other/pkg",
            "fn original<T>(value: T) -> T\n value\nend\npub fn direct = original\n".into(),
        ),
        (
            "consumer/pkg",
            "pub fn direct<T>(value: T) -> Bool\n false\nend\n".into(),
        ),
    ] {
        extend_surface_module(&mut module, package_owned_module(&source, package, "api"));
    }

    module
}

#[test]
fn generic_public_scheme_aliases_renamed_imports_share_callable_and_failure_owners() {
    let module = renamed_import_publication_project();
    let lowered = lower_checked_surface_module(&module);
    assert_eq!(
        lowered
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.id == "type.variant_refinement_private")
            .count(),
        2,
        "{:#?}",
        lowered.diagnostics
    );
    assert!(lowered.core.is_none());
    assert!(lowered.ir.is_none());
    let env = TypeEnvironment::from_module(&module);
    assert!(env.function("original").is_some());
    let calls = facts(&module, "caller");
    assert_eq!(calls.generic.len(), 2);
    assert!(calls.generic.values().all(|instance| {
        instance.target_name == "other/pkg::api::original"
            && instance.params == [instance.result.clone()]
    }));

    for (name, owner, cause_owner) in [
        ("direct", "consumer/pkg::app", "consumer/pkg::app"),
        ("local", "consumer/pkg::app", "consumer/pkg::app"),
        ("direct", "dependency/pkg::api", "dependency/pkg::api"),
        ("imported", "consumer/pkg::app", "dependency/pkg::api"),
        ("forwarded", "consumer/pkg::app", "dependency/pkg::api"),
    ] {
        assert!(
            env.unqualified_function_in_owner(
                name,
                Some(owner),
                Some(owner.split("::").next().unwrap())
            )
            .found()
            .is_none(),
            "{owner}::{name}"
        );
        let unpublished = lowered
            .unpublished_declarations
            .iter()
            .find(|declaration| {
                declaration.name == name && declaration.module_name.as_deref() == Some(owner)
            })
            .unwrap();
        let variant = if cause_owner == "consumer/pkg::app" {
            "LocalState"
        } else {
            "State"
        };
        let exposure = lowered
            .diagnostics
            .iter()
            .find(|diagnostic| {
                diagnostic
                    .message
                    .contains(&format!("{cause_owner}::{variant}::Hidden"))
            })
            .unwrap();
        assert_eq!(exposure.id, "type.variant_refinement_private");
        assert_eq!(unpublished.causal_diagnostics.len(), 1, "{unpublished:#?}");
        assert_eq!(
            unpublished.causal_diagnostics[0].span,
            exposure.span.clone().unwrap(),
            "{owner}::{name}"
        );
    }
    assert!(
        lowered
            .unpublished_declarations
            .iter()
            .all(|declaration| declaration.name != "good")
    );
}
