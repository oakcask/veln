use super::argument_admission::assert_effects;
use super::*;

// Compiler transaction regression: semantic annotation rejection must survive
// owner prevalidation and a perfectly usable block tail/recovery type. Only the
// failed invocation and its provisional Int completion are discarded.
fn annotation_case(statement: &str, diagnostic: Option<&str>) {
    for owned in [false, true] {
        for callee in ["consume", "sink", "local"] {
            let completion = if diagnostic.is_some() {
                "Int"
            } else {
                "String"
            };
            let source = format!(
                "fn consume<T, effect E>(value: T) -> () effects [net]\n ()\nend\n\
                 pub fn sink = consume\nfn identity<T>(value: T) -> T\n value\nend\n\
                 fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n\
                 fn argument() -> () effects [fs]\n ()\nend\n\
                 fn wrapper() -> ()\n let local = sink\n let xs = []\n\
                 {callee}<Int>(begin\n argument()\n {statement}\n identity<Vec<{completion}>>(xs)\n 0\n end)\n\
                 kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n"
            );
            let module = if owned {
                package_owned_module(&source, "consumer/pkg", "app")
            } else {
                let parsed = parse(&SourceFile::new("main.veln", &source));
                assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
                lower_surface_ast(&parsed.tree)
            };
            let diagnostics = analyze_surface_module(&module);
            let expected: &[&str] = if diagnostic.is_some() {
                &["db", "fs"]
            } else {
                &["db", "fs", "net"]
            };
            if owned {
                let env = TypeEnvironment::from_module(&module);
                let mut effects = env
                    .function_path_in_owner(
                        &["wrapper".into()],
                        Some("consumer/pkg::app"),
                        Some("consumer/pkg"),
                    )
                    .unwrap()
                    .effects
                    .clone();
                effects.sort();
                assert_eq!(effects, expected, "{source}\n{diagnostics:#?}");
            } else {
                assert_effects(&module, expected, &source);
            }
            let primary = diagnostics
                .iter()
                .filter(|d| d.id != "effect.missing_public")
                .collect::<Vec<_>>();
            assert_eq!(
                primary.len(),
                usize::from(diagnostic.is_some()),
                "{owned}/{source}\n{diagnostics:#?}"
            );
            if let Some(id) = diagnostic {
                assert_eq!(primary[0].id, id, "{source}\n{diagnostics:#?}");
                let span = primary[0].span.as_ref().unwrap();
                assert!(
                    source
                        .lines()
                        .nth(span.start.line - 1)
                        .unwrap()
                        .contains("let "),
                    "{primary:#?}"
                );
            }
            let mut missing = diagnostics
                .iter()
                .filter(|d| d.id == "effect.missing_public")
                .map(|d| {
                    expected
                        .iter()
                        .find(|label| d.message.contains(&format!("`{label}`")))
                        .copied()
                        .unwrap_or("unexpected")
                })
                .collect::<Vec<_>>();
            missing.sort();
            assert_eq!(missing, expected, "{source}\n{diagnostics:#?}");
            let checked = facts(&module, "wrapper");
            assert_eq!(
                checked
                    .generic
                    .values()
                    .filter(|i| i.target_name.ends_with("consume"))
                    .count(),
                usize::from(diagnostic.is_none()),
                "{source}"
            );
            if let Some(consume) = checked
                .generic
                .values()
                .find(|instance| instance.target_name.ends_with("consume"))
            {
                assert_eq!(consume.params.as_slice(), &[Type::int()], "{source}");
                assert_eq!(consume.result, Type::unit(), "{source}");
            }
            let keep = checked
                .generic
                .values()
                .find(|i| i.target_name.ends_with("keep"))
                .unwrap();
            assert_eq!(
                keep.params.as_slice(),
                &[Type::vec(Type::string())],
                "{source}"
            );
            assert_eq!(keep.result, Type::vec(Type::string()), "{source}");
            assert!(checked.row_calls.is_empty());
            assert!(checked.generic_values.is_empty());
        }
    }
}

#[test]
fn joint_annotations_reject_semantically_invalid_types_without_committing_recovery() {
    for binding in ["_", "value"] {
        for (ty, initializer, diagnostic) in [
            ("Int::Bogus", "0", "type.variant_refinement_base"),
            ("Vec<Int::Bogus>", "[0]", "type.variant_refinement_base"),
            ("Vec<UInt8>", "[]", "schema.exact_width_primitive"),
        ] {
            annotation_case(
                &format!("let {binding}: {ty} = {initializer}"),
                Some(diagnostic),
            );
        }
    }
}

#[test]
fn joint_annotations_keep_legal_controls_and_independent_string_completion() {
    for binding in ["_", "value"] {
        for (ty, initializer) in [
            ("Int", "0"),
            ("Vec<Int>", "[0]"),
            ("Vec<String>", "[]"),
            ("Option<Int>::Some", "Some(0)"),
        ] {
            annotation_case(&format!("let {binding}: {ty} = {initializer}"), None);
        }
    }
}
