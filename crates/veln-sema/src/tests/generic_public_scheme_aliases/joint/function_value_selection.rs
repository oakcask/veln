use super::*;

const DECLARATIONS: &str = "fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\n\
    pub fn sink = consume\nfn identity<T>(x: T) -> T\n x\nend\n\
    fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\n\
    pub fn kept = keep\nfn argument() -> () effects [fs]\n ()\nend\n";

// Ordinary scheme shapes may help sibling inference, but only a selected
// monotype can admit an initializer. Check observable facts and inferred effects
// as well as diagnostics: a good tail cannot undo an earlier selection failure.
#[test]
fn joint_function_value_selection_rejects_rigid_row_context_without_leaking_completion() {
    for reference in ["identity", "local"] {
        for completion in [false, true] {
            for (annotation, rejection) in [
                (
                    "fn(Int) -> Int effects [...R]",
                    Some("type.generic_ambiguity"),
                ),
                ("fn(Int) -> String", Some("type.mismatch")),
                ("fn(Int) -> Int", None),
            ] {
                let before = if completion { " let xs = []\n" } else { "" };
                let inside = if completion {
                    " identity<Vec<Int>>(xs)\n"
                } else {
                    ""
                };
                let after = if completion {
                    " kept<String>(xs)\n let fixed: Vec<String> = xs\n"
                } else {
                    ""
                };
                let source = format!(
                    "{DECLARATIONS}fn wrapper<effect R>() -> ()\n let local = ((identity))\n{before}\
                     sink<Int>(begin\n argument()\n let f: {annotation} = {reference}\n{inside}\
                     1\n end)\n{after} ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                let mut effects = TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects
                    .clone();
                effects.sort();
                let expected = if rejection.is_none() {
                    vec!["fs", "net"]
                } else if completion {
                    vec!["db", "fs"]
                } else {
                    vec!["fs"]
                };
                assert_eq!(effects, expected, "{source}\n{diagnostics:#?}");
                let type_errors = diagnostics
                    .iter()
                    .filter(|d| d.id != "effect.missing_public")
                    .collect::<Vec<_>>();
                if let Some(rejection) = rejection {
                    assert_eq!(type_errors.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(type_errors[0].id, rejection);
                } else {
                    // The accepted Int instance really completes xs; later
                    // String uses reject rather than changing that instance.
                    assert_eq!(
                        type_errors.len(),
                        if completion { 2 } else { 0 },
                        "{source}\n{diagnostics:#?}"
                    );
                    assert!(type_errors.iter().all(|d| d.id == "type.mismatch"));
                }
                assert_eq!(
                    diagnostics.len(),
                    type_errors.len() + expected.len(),
                    "{diagnostics:#?}"
                );
                assert_function_selection_facts(&module, rejection.is_some(), completion);
            }
        }
    }
}

fn assert_function_selection_facts(module: &SurfaceModule, rejected: bool, completion: bool) {
    let checked = facts(module, "wrapper");
    assert!(checked.row_calls.is_empty());
    if rejected {
        assert!(checked.generic_values.is_empty());
        assert_eq!(checked.generic.len(), usize::from(completion));
        for instance in checked.generic.values() {
            assert_eq!(instance.target_name, "keep");
            assert_eq!(instance.params.as_slice(), &[Type::vec(Type::string())]);
            assert_eq!(instance.result, Type::vec(Type::string()));
        }
    } else {
        assert_eq!(checked.generic_values.len(), 1);
        assert_eq!(checked.generic.len(), 1 + usize::from(completion));
        let instance = checked
            .generic
            .values()
            .find(|i| i.target_name == "consume")
            .unwrap();
        assert_eq!(instance.target_name, "consume");
        assert_eq!(instance.params.as_slice(), &[Type::int()]);
        assert_eq!(instance.result, Type::unit());
    }
}

#[test]
fn joint_function_value_selection_rejects_row_masked_direct_shapes_but_accepts_selected_callbacks()
{
    for reference in ["identity", "local"] {
        for selected in [false, true] {
            let source = format!(
                "fn identity<T>(x: T) -> T\n x\nend\n\
                 fn apply<T, effect E>(f: fn(T) -> T effects [...E], x: T) -> T effects [stdio, ...E]\n f(x)\nend\n\
                 pub fn renamed = apply\nfn wrapper() -> ()\n let local = ((identity))\n{}\
                 renamed<Int>({}, 1)\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n",
                if selected {
                    format!(" let fixed: fn(Int) -> Int = {reference}\n")
                } else {
                    String::new()
                },
                if selected { "fixed" } else { reference },
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(
                diagnostics[0].id,
                if selected {
                    "effect.missing_public"
                } else {
                    "type.generic_ambiguity"
                }
            );
            let env = TypeEnvironment::from_module(&module);
            assert_eq!(
                env.function("wrapper").unwrap().effects,
                if selected { vec!["stdio"] } else { vec![] }
            );
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), usize::from(selected));
            assert_eq!(checked.generic_values.len(), usize::from(selected));
            assert!(checked.row_calls.is_empty());
            if selected {
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "apply");
                assert_eq!(instance.result, Type::int());
            }
        }
    }
}
