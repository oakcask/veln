use super::argument_admission::assert_effects;
use super::*;

const DECLARATIONS: &str =
    "fn consume<T, effect E>(value: T) -> T effects [net]\n value\nend\npub fn sink = consume\n";

// These are compiler admission tests: the body checker, inferred effects and
// checked call facts must agree, including when the argument reads a new local.
fn assert_binding_admission(body: &str, rejection: Option<&str>) {
    for callee in ["consume", "sink", "local"] {
        let source = format!(
            "{DECLARATIONS}fn wrapper() -> Int\n let local = sink\n {callee}<Int>(begin\n {body}\n end)\nend\npub fn caller() -> Int\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        let effects: &[&str] = if rejection.is_none() { &["net"] } else { &[] };
        assert_effects(&module, effects, &source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(
            diagnostics[0].id,
            rejection.unwrap_or("effect.missing_public"),
            "{source}\n{diagnostics:#?}"
        );
        let checked = facts(&module, "wrapper");
        assert_eq!(
            checked.generic.len(),
            usize::from(rejection.is_none()),
            "{source}"
        );
        if rejection.is_none() {
            let instance = checked.generic.values().next().unwrap();
            assert_eq!(instance.target_name, "consume");
            assert_eq!(instance.params.as_slice(), &[Type::int()]);
            assert_eq!(instance.result, Type::int());
        }
    }
}

#[test]
fn joint_binding_admission_preserves_defer_captured_shadow_identity() {
    for body in [
        "let x = ()\n defer x\n let x = 2\n x",
        "let x = 1\n defer\n let x = x\n let copied: Int = x\n ()\n end\n let x = 2\n x",
        "let x = 1\n let x = begin\n defer\n let copied = x\n ()\n end\n 2\n end\n x",
        "let x = 1\n let Some(x) = begin\n defer\n let copied = x\n ()\n end\n Some(2)\n end\n x",
        "let x = 1\n defer\n match true\n true => begin\n let captured = x\n ()\n end\n false => ()\n end\n end\n let x = 2\n x",
        "let x = 1\n defer\n let captured = x\n ()\n end\n let x = 2\n x",
        "let x = 1\n defer\n let captured = x\n let x = \"cleanup\"\n let copied: String = x\n ()\n end\n let x = 2\n x",
        "let x = 1\n defer\n begin\n let captured = x\n ()\n end\n ()\n end\n let x = 2\n x",
        "let x = 1\n begin\n defer\n let captured = x\n ()\n end\n let x = \"inner\"\n let copied: String = x\n ()\n end\n let x = 2\n x",
    ] {
        assert_binding_admission(body, None);
    }
}

#[test]
fn joint_binding_admission_rejects_uncaptured_and_replacement_duplicates() {
    for body in [
        "defer\n let x = 1\n let captured = x\n let x = 2\n ()\n end\n 0",
        "let x = 1\n defer\n ()\n end\n let x = 2\n x",
        "let x = 1\n defer\n let captured = x\n ()\n end\n let x = 2\n let x = 3\n x",
        "let x = 1\n defer\n let captured = x\n ()\n end\n match x\n x => x\n end",
        "let x = 1\n let alias = x\n defer\n let captured = alias\n ()\n end\n let x = 2\n x",
    ] {
        assert_binding_admission(body, Some("name.duplicate"));
    }
    assert_binding_admission(
        "defer\n let captured = x\n ()\n end\n let x = 2\n x",
        Some("name.unresolved"),
    );
}

#[test]
fn joint_binding_admission_reads_constructor_record_and_nested_payloads() {
    for body in [
        "let Some(x) = Some(1)\n x",
        "let Some(Some(x)) = Some(Some(1))\n x",
        "let Some({value: x}) = Some({value: 1})\n x",
        "let {value: Some(x)} = {value: Some(1)}\n x",
        "let Some(x) = Some(1)\n defer\n let captured = x\n ()\n end\n let Some(x) = Some(2)\n x",
    ] {
        assert_binding_admission(body, None);
    }
    assert_binding_admission(
        "let x = 1\n let Some(x) = Some(2)\n x",
        Some("name.duplicate"),
    );
}

#[test]
fn joint_binding_admission_effect_traversal_exports_payload_bindings() {
    for statement in [
        "let Some(x) = Some(1)",
        "let Some({value: x}) = Some({value: 1})",
        "let {value: Some(x)} = {value: Some(1)}",
    ] {
        for callee in ["consume", "sink", "local"] {
            let source = format!(
                "{DECLARATIONS}fn wrapper() -> Int\n let local = sink\n {statement}\n {callee}<Int>(begin\n x\n end)\nend\npub fn caller() -> Int\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_effects(&module, &["net"], &source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public");
            assert_eq!(facts(&module, "wrapper").generic.len(), 1, "{source}");
        }
    }
}

#[test]
fn joint_binding_admission_defer_capture_survives_rejected_call_rollback() {
    for call in ["f<Int>(\"bad\")", "f<Int>()"] {
        let source = format!(
            "{DECLARATIONS}fn identity<T>(value: T) -> T\n value\nend\nfn wrapper() -> Int\n let f = identity\n defer\n let bad = {call}\n ()\n end\n let f = sink\n f<Int>(begin\n 1\n end)\nend\npub fn caller() -> Int\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_effects(&module, &["net"], &source);
        assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
        assert!(!diagnostics.iter().any(|d| d.id == "name.duplicate"));
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 1);
        assert_eq!(
            checked.generic.values().next().unwrap().target_name,
            "consume"
        );
    }
}

#[test]
fn joint_binding_admission_capture_subsets_keep_unread_collision_inputs() {
    for (setup, accepted) in [
        ("let x = 1", false),
        ("let x = 1\n defer\n let captured = x\n ()\n end", true),
        (
            "let x = 1\n defer\n let captured = x\n ()\n end\n let x = 2",
            false,
        ),
        (
            "let x = 1\n let alias = x\n defer\n let captured = alias\n ()\n end",
            false,
        ),
    ] {
        for callee in ["consume", "sink", "local"] {
            let source = format!(
                "{DECLARATIONS}fn wrapper() -> Int\n let local = sink\n {setup}\n {callee}<Int>(begin\n let x = 3\n 42\n end)\nend\npub fn caller() -> Int\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let effects: &[&str] = if accepted { &["net"] } else { &[] };
            assert_effects(&module, effects, &source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(
                diagnostics[0].id,
                if accepted {
                    "effect.missing_public"
                } else {
                    "name.duplicate"
                }
            );
            assert_eq!(
                facts(&module, "wrapper").generic.len(),
                usize::from(accepted)
            );
        }
    }
}

#[test]
fn joint_binding_admission_constructor_payloads_keep_their_nominal_owner() {
    for nested in [false, true] {
        for callee in ["consume", "sink", "local"] {
            let (pattern, initializer) = if nested {
                (
                    "selected::Box::Pack(Some({value: x}))",
                    "selected::Box::Pack(Some({value: 1}))",
                )
            } else {
                ("selected::Box::Pack(x)", "selected::Box::Pack(1)")
            };
            for in_argument in [true, false] {
                let binding = format!("let {pattern} = {initializer}");
                let (before, argument) = if in_argument {
                    (String::new(), format!("{binding}\n x"))
                } else {
                    (binding, "x".into())
                };
                let source = format!(
                    "use values as selected\n{DECLARATIONS}type Box<T>\n Pack(value: String)\nend\nfn wrapper() -> Int\n let local = sink\n {before}\n {callee}<Int>(begin\n {argument}\n end)\nend\npub fn caller() -> Int\n wrapper()\nend\n"
                );
                let module = merged_modules_with_identities(vec![
                    ("app", SourceFile::new("app.veln", &source)),
                    (
                        "values",
                        SourceFile::new(
                            "values.veln",
                            "pub type Box<T>\n pub Pack(value: T)\nend\n",
                        ),
                    ),
                ]);
                let diagnostics = analyze_surface_module(&module);
                assert_effects(&module, &["net"], &source);
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "effect.missing_public");
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 1);
                assert_eq!(
                    checked.generic.values().next().unwrap().params.as_slice(),
                    &[Type::int()]
                );
            }
        }
    }
}

#[test]
fn joint_binding_admission_captures_generic_callees_and_transparent_alias_initializers() {
    for statement in [
        "let captured = f<Int>(1)",
        "let captured = f(1)",
        "let captured: Int = f(1)",
        "let captured = 1 |> f()",
        "let captured = begin\n let f = replacement\n let copied = f<Int>(1)\n 1\n end |> f()",
        "let alias = f",
    ] {
        let source = format!(
            "{DECLARATIONS}fn identity<T>(value: T) -> T\n value\nend\nfn replacement<T>(value: T) -> T\n value\nend\nfn wrapper() -> Int\n sink<Int>(begin\n let f = identity\n defer\n {statement}\n ()\n end\n let f = replacement\n let after = f<String>(\"new\")\n 1\n end)\nend\npub fn caller() -> Int\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_effects(&module, &["net"], &source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        let checked = facts(&module, "wrapper");
        assert_eq!(
            checked.generic.len(),
            if statement == "let alias = f" {
                2
            } else if statement.contains("let copied") {
                4
            } else {
                3
            },
            "{source}"
        );
        let replacement = checked
            .generic
            .values()
            .find(|i| i.target_name == "replacement" && i.result == Type::string())
            .unwrap();
        assert_eq!(replacement.result, Type::string());
    }
}

#[test]
fn joint_binding_admission_rejected_patterns_roll_back_completion_not_argument_effects() {
    for (statement, rejection) in [
        ("let x = 1\n let Some(x) = Some(2)", "name.duplicate"),
        (
            "let Some({missing: x}) = Some({present: 1})",
            "type.field_missing",
        ),
        ("let Err(x) = Some(1)", "type.mismatch"),
    ] {
        for callee in ["consume", "sink", "local"] {
            let source = format!(
                "{DECLARATIONS}fn identity<T>(value: T) -> T\n value\nend\nfn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\nfn argument() -> () effects [fs]\n ()\nend\nfn wrapper() -> ()\n let local = sink\n let xs = []\n {callee}<Int>(begin\n argument()\n {statement}\n identity<Vec<Int>>(xs)\n 0\n end)\n kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_effects(&module, &["db", "fs"], &source);
            assert_eq!(diagnostics.len(), 3, "{source}\n{diagnostics:#?}");
            assert!(
                diagnostics.iter().any(|d| d.id == rejection),
                "{source}\n{diagnostics:#?}"
            );
            let checked = facts(&module, "wrapper");
            assert!(!checked.generic.values().any(|i| i.target_name == "consume"));
            let kept = checked
                .generic
                .values()
                .find(|i| i.target_name == "keep")
                .unwrap();
            assert_eq!(kept.params.as_slice(), &[Type::vec(Type::string())]);
        }
    }
}

#[test]
fn joint_binding_admission_has_bounded_capture_and_payload_work() {
    let work = [16, 32, 64].map(|count| {
        let mut source = format!("{DECLARATIONS}fn wrapper() -> ()\n");
        for value in 0..count {
            source.push_str(&format!(
                "sink<Int>(begin\n let Some({{value: x}}) = Some({{value: {value}}})\n defer\n let captured = x\n ()\n end\n let Some(x) = Some({value})\n x\n end)\n"
            ));
        }
        source.push_str(" ()\nend\npub fn caller() -> ()\n wrapper()\nend\n");
        let start = std::time::Instant::now();
        let parsed = parse(&SourceFile::new("main.veln", &source));
        assert!(parsed.diagnostics.is_empty());
        let parse_time = start.elapsed();
        let start = std::time::Instant::now();
        let module = lower_surface_ast(&parsed.tree);
        let lower_time = start.elapsed();
        crate::aggregate_type_join::reset_work();
        let start = std::time::Instant::now();
        let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        let analyze_time = start.elapsed();
        let work = clones + crate::aggregate_type_join::take_work();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert_effects(&module, &["net"], &source);
        assert_eq!(facts(&module, "wrapper").generic.len(), count);
        eprintln!("joint binding admission count={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={analyze_time:?}, work={work}");
        work
    });
    for pair in work.windows(2) {
        assert!(pair[1] <= pair[0] * 3, "{work:?}");
    }
}

#[test]
fn joint_binding_admission_retry_does_not_move_a_later_capture_before_a_duplicate() {
    for callee in ["consume", "sink", "local"] {
        let source = format!(
            "{DECLARATIONS}fn wrapper() -> Int\n let local = sink\n let x = 1\n {callee}<Int>(begin\n defer\n let Some(x) = Some(2)\n let captured = x\n ()\n end\n 0\n end)\nend\npub fn caller() -> Int\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_effects(&module, &[], &source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "name.duplicate");
        assert!(facts(&module, "wrapper").generic.is_empty());
    }
}
