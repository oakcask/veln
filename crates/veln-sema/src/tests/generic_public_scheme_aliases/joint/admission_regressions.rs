use super::argument_admission::assert_effects;
use super::*;

const TAKE: &str =
    "fn take<T, effect E>(x: T) -> T effects [stdio]\n x\nend\npub fn renamed = take\n";

#[test]
fn joint_admission_reads_module_data_with_its_owner_and_scoped_identity() {
    let (module, diagnostics) = analyze(&format!(
        "let number: Int = 42\n{TAKE}fn wrapper() -> ()\n renamed<Int>(number)\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
    ));
    assert_effects(&module, &["stdio"], "same-module data");
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(facts(&module, "wrapper").generic.len(), 1);

    for (setup, scrutinee, argument) in [
        ("", "selected::current", "selected::current"),
        ("", "selected::holder.state", "selected::holder.state"),
        (
            "let alias = selected::holder",
            "alias.state",
            "selected::holder.state",
        ),
        (
            "let alias = selected::holder",
            "selected::holder.state",
            "alias.state",
        ),
        ("", "selected::current", "begin\n selected::current\n end"),
    ] {
        let source = format!(
            "use values as selected\n{TAKE}fn wrapper() -> ()\n {setup}\n match {scrutinee}\n selected::State::Ready => renamed<selected::State::Ready>({argument})\n selected::State::Closed => selected::State::Ready\n end\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
        );
        let module = merged_modules_with_identities(vec![
            ("app", SourceFile::new("app.veln", &source)),
            (
                "values",
                SourceFile::new(
                    "values.veln",
                    "pub type State\n pub Ready\n pub Closed\nend\npub let number: Int = 42\npub let current: State = Ready\npub let holder: {state: State} = {state: Ready}\n",
                ),
            ),
        ]);
        let diagnostics = analyze_surface_module(&module);
        let environment = TypeEnvironment::from_module(&module);
        let wrapper = environment.function("wrapper").unwrap();
        assert_eq!(wrapper.effects, ["stdio"], "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert_eq!(facts(&module, "wrapper").generic.len(), 1, "{source}");
    }
}

#[test]
fn joint_admission_matches_body_literal_pattern_recovery() {
    for literal in ["42", "\"bad\"", "()", "true"] {
        let source = format!(
            "{TAKE}fn wrapper() -> ()\n renamed<String>(match true\n {literal} => \"yes\"\n _ => \"ok\"\n end)\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_effects(&module, &["stdio"], &source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert_eq!(facts(&module, "wrapper").generic.len(), 1);
    }
}

#[test]
fn joint_admission_propagates_rejected_leaves_and_let_patterns_through_normal_tails() {
    for (initializer, id, accepted) in [
        (
            "let f: fn(Int) -> String = identity",
            "type.mismatch",
            false,
        ),
        ("let x = {present: 0}.missing", "type.field_missing", false),
        ("let x = 1?", "type.mismatch", false),
        (
            "let {missing: value} = {present: 0}",
            "type.field_missing",
            false,
        ),
        ("let {present: value} = {present: 0}", "", true),
        ("let f: fn(Int) -> Int = identity", "", true),
        ("let alias = identity", "", true),
    ] {
        for completion in [
            "identity<Vec<Int>>(values)",
            "identity<Vec<String>>(values)",
            "()",
        ] {
            if accepted && completion.contains("Int") {
                continue;
            }
            let alias = if completion == "()" {
                ""
            } else {
                "let values = xs"
            };
            let source = format!(
                "fn consume<U, effect F>(x: Int, y: U) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
                 fn identity<T>(x: T) -> T\n x\nend\nfn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n\
                 fn argument() -> () effects [fs]\n ()\nend\nfn wrapper() -> ()\n let xs = []\n\
                 sink<Int>(begin\n argument()\n {initializer}\n {alias}\n {completion}\n 0\n end, 1)\n\
                 kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let effects: &[&str] = if accepted {
                &["db", "fs", "net"]
            } else {
                &["db", "fs"]
            };
            assert_effects(&module, effects, &source);
            assert_eq!(
                diagnostics.len(),
                effects.len() + usize::from(!accepted),
                "{source}\n{diagnostics:#?}"
            );
            if !accepted {
                assert!(diagnostics.iter().any(|d| d.id == id), "{diagnostics:#?}");
            }
            let checked = facts(&module, "wrapper");
            assert_eq!(
                checked
                    .generic
                    .values()
                    .filter(|i| i.target_name == "consume")
                    .count(),
                usize::from(accepted)
            );
            let keep = checked
                .generic
                .values()
                .find(|i| i.target_name == "keep")
                .unwrap();
            assert_eq!(keep.params.as_slice(), &[Type::vec(Type::string())]);
            assert!(checked.row_calls.is_empty());
        }
    }
}

#[test]
fn joint_admission_rejects_match_domain_and_coverage_errors_not_legal_residuals() {
    for (expression, id) in [
        (
            "match state\n Ready => renamed<Int>(match state\n Closed => 1\n Ready => 1\n end)\n Closed => 1\n end",
            "type.match_impossible_variant",
        ),
        (
            "match state\n Ready => renamed<Int>(match state\n Ready => 1\n Ready => 1\n end)\n Closed => 1\n end",
            "type.match_redundant_arm",
        ),
        (
            "renamed<Int>(match state\n Ready => 1\n end)",
            "type.match_non_exhaustive",
        ),
        (
            "renamed<Int>(match begin\n state\n end\n Ready => 1\n end)",
            "type.match_non_exhaustive",
        ),
        (
            "match state\n Ready => renamed<Int>(match state\n Ready => 1\n end)\n Closed => 1\n end",
            "",
        ),
        (
            "renamed<Int>(match state\n Ready => 1\n Closed => 1\n end)",
            "",
        ),
    ] {
        for independent in ["", "argument()"] {
            let expression =
                expression.replace("=> 1", &format!("=> begin\n {independent}\n 1\n end"));
            let source = format!(
                "pub type State\n Ready\n Closed\nend\n{TAKE}fn argument() -> () effects [fs]\n ()\nend\n\
                 fn wrapper(state: State) -> ()\n {expression}\n ()\nend\npub fn caller(state: State) -> ()\n wrapper(state)\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let mut effects = Vec::new();
            if !independent.is_empty() {
                effects.push("fs");
            }
            if id.is_empty() {
                effects.push("stdio");
            }
            assert_effects(&module, &effects, &source);
            assert_eq!(
                diagnostics.len(),
                effects.len() + usize::from(!id.is_empty()),
                "{source}\n{diagnostics:#?}"
            );
            if !id.is_empty() {
                assert!(diagnostics.iter().any(|d| d.id == id), "{diagnostics:#?}");
            }
            assert_eq!(
                facts(&module, "wrapper").generic.len(),
                usize::from(id.is_empty())
            );
        }
    }
}

#[test]
fn joint_admission_does_not_revive_private_invalid_or_colliding_module_values() {
    for declarations in [
        "let number: Int = 42",
        "pub let number: Int = \"bad\"",
        "pub let number: Int = 42\npub let number: Int = 43",
        "pub let number: Missing = 42",
    ] {
        let source = format!(
            "use values as selected\n{TAKE}fn wrapper() -> ()\n renamed<Int>(selected::number)\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
        );
        let module = merged_modules_with_identities(vec![
            ("app", SourceFile::new("app.veln", &source)),
            ("values", SourceFile::new("values.veln", declarations)),
        ]);
        let diagnostics = analyze_surface_module(&module);
        assert!(!diagnostics.is_empty(), "{declarations}");
        assert!(
            diagnostics.iter().all(|d| d.id != "effect.missing_public"),
            "{declarations}\n{diagnostics:#?}"
        );
        assert_effects(&module, &[], declarations);
        let mut environment = TypeEnvironment::from_module(&module);
        let mut interner = crate::analysis::VariantDiagnosticInterner::default();
        crate::analysis::check_module_values(&module, &mut environment, &mut interner);
        let wrapper = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("wrapper"))
            .unwrap();
        assert!(
            crate::analysis::check_function_body_with_facts(wrapper, &environment, &mut interner)
                .checked_call_types
                .generic
                .is_empty(),
            "{declarations}"
        );
    }
}

#[test]
fn joint_admission_module_data_lookup_keeps_dependency_package_ownership() {
    let source = format!(
        "use values as selected from \"dependency/pkg\"\n{TAKE}fn wrapper() -> ()\n renamed<Int>(selected::number)\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
    );
    let mut module = package_owned_module(&source, "consumer/pkg", "app");
    extend_surface_module(
        &mut module,
        package_owned_module("pub let number: Int = 42\n", "dependency/pkg", "values"),
    );
    extend_surface_module(
        &mut module,
        package_owned_module(
            "pub let number: String = \"other\"\n",
            "other/pkg",
            "values",
        ),
    );
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_effects(&module, &["stdio"], &source);
    assert_eq!(facts(&module, "wrapper").generic.len(), 1);
}

#[test]
fn joint_admission_module_refinement_does_not_escape_its_arm() {
    let source = format!(
        "use values as selected\n{TAKE}fn other<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn outside = other\nfn wrapper() -> ()\n match selected::current\n selected::State::Ready => renamed<selected::State::Ready>(selected::current)\n selected::State::Closed => selected::State::Ready\n end\n outside<selected::State::Ready>(begin\n selected::current\n end)\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
    );
    let module = merged_modules_with_identities(vec![
        ("app", SourceFile::new("app.veln", &source)),
        (
            "values",
            SourceFile::new(
                "values.veln",
                "pub type State\n pub Ready\n pub Closed\nend\npub let current: State = Ready\n",
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(diagnostics.iter().any(|d| d.id == "type.variant_mismatch"));
    assert_effects(&module, &["stdio"], &source);
    assert_eq!(facts(&module, "wrapper").generic.len(), 1);
}
