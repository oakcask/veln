use super::*;

// Handler clauses use a different body-checker constructor. Source ownership,
// not the synthetic name's spelling, determines its prevalidation policy. Test
// that prevalidated synthetic bodies keep recovery context without accepting
// the unavailable ordinary substitution.
#[test]
fn synthetic_unresolved_consumer_context_matches_body_refinement_recovery() {
    for package_owned in [false, true] {
        for synthetic in [false, true] {
            for explicit in ["Missing", "Absent<Int>::Yes"] {
                let call = format!("rejected<{explicit}>(renamed<Int>(argument()))");
                let dispatch = if synthetic {
                    format!(
                        "effect Trigger\n run() -> ()\nend\n\
                         handler selected() for Trigger\n run() => begin\n {call}\n ()\n end\nend\n\
                         fn wrapper() -> ()\n handle perform Trigger::run() with selected()\nend\n"
                    )
                } else {
                    format!("fn wrapper() -> ()\n {call}\n ()\nend\n")
                };
                let source = format!(
                    "fn inner<U, effect E>(x: U) -> U effects [stdio]\n x\nend\n\
                     pub fn renamed = inner\n\
                     fn outer<T>(text: String) -> () effects [net]\n ()\nend\n\
                     pub fn rejected = outer\nfn argument() -> Int effects [fs]\n 1\nend\n\
                     {dispatch}pub fn caller() -> ()\n wrapper()\nend\n"
                );
                let module = if package_owned {
                    package_owned_module(&source, "consumer/pkg", "app")
                } else {
                    let parsed = parse(&SourceFile::new("main.veln", &source));
                    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
                    lower_surface_ast(&parsed.tree)
                };
                let diagnostics = analyze_surface_module(&module);
                let rejected_result = diagnostics.iter().any(|d| d.id == "type.mismatch");
                let environment = TypeEnvironment::from_module(&module);
                let owner = &module.functions[0];
                let wrapper = environment
                    .unqualified_function_in_owner(
                        "wrapper",
                        owner.module_name.as_deref(),
                        owner.package_name.as_deref(),
                    )
                    .found()
                    .unwrap();
                let mut effects = wrapper.effects.clone();
                effects.sort();
                if !synthetic {
                    assert!(
                        diagnostics.iter().any(|d| d.id == "name.unresolved"),
                        "{source}\n{diagnostics:#?}"
                    );
                }
                let expected_rejection = explicit == "Missing" || (package_owned && synthetic);
                assert_eq!(
                    rejected_result, expected_rejection,
                    "{source}\n{diagnostics:#?}"
                );
                if rejected_result {
                    assert_parameter_result_rejection(
                        &source,
                        "renamed<Int>(argument())",
                        &diagnostics,
                    );
                }
                assert_eq!(
                    effects,
                    if rejected_result {
                        vec!["fs"]
                    } else {
                        vec!["fs", "stdio"]
                    },
                    "package_owned={package_owned} synthetic={synthetic} explicit={explicit}\n{diagnostics:#?}"
                );
            }
        }
    }
}
