use super::*;

const DECLARATIONS: &str = "fn noisy<T, effect E>(x: Int) -> Int effects [stdio]\n x\nend\n\
    pub fn exported = noisy\n\
    fn identity<T>(x: T) -> T\n x\nend\n\
    fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\n\
    pub fn kept = keep\nfn argument() -> () effects [fs]\n ()\nend\n";

fn assert_wrapper_effects(module: &SurfaceModule, expected: &[&str], source: &str) {
    let mut actual = TypeEnvironment::from_module(module)
        .function("wrapper")
        .unwrap()
        .effects
        .clone();
    actual.sort();
    assert_eq!(actual, expected, "{source}");
}

#[test]
fn joint_value_admission_rolls_back_completion_and_keeps_independent_effects() {
    for reference in ["noisy", "exported", "local"] {
        for independent in ["", " argument()\n"] {
            for (binders, suffix, param) in [
                ("<U, effect F>", "<Int>", "U"),
                ("<U>", "<Int>", "U"),
                ("<U>", "", "U"),
                ("", "", "Int"),
            ] {
                let source = format!(
                    "{DECLARATIONS}fn consume{binders}(x: Int, y: {param}) -> () effects [net]\n ()\nend\n\
                     pub fn sink = consume\nfn wrapper() -> ()\n let alias = exported\n let local = ((alias))\n let xs = []\n\
                     sink{suffix}(begin\n{independent} let f: fn(Int) -> Int effects [stdio] = {reference}\n\
                     let values = xs\n identity<Vec<Int>>(values)\n 0\n end, 1)\n\
                     let result = kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                     pub fn caller() -> ()\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                let expected = if independent.is_empty() {
                    vec!["db"]
                } else {
                    vec!["db", "fs"]
                };
                assert_wrapper_effects(&module, &expected, &source);
                assert_eq!(
                    diagnostics.len(),
                    expected.len() + 1,
                    "{source}\n{diagnostics:#?}"
                );
                assert_eq!(
                    diagnostics
                        .iter()
                        .filter(|d| d.id == "type.explicit_type_arguments")
                        .count(),
                    1,
                    "{diagnostics:#?}"
                );
                for effect in expected {
                    assert!(
                        diagnostics.iter().any(|d| d.id == "effect.missing_public"
                            && d.message.contains(&format!("`{effect}`"))),
                        "{diagnostics:#?}"
                    );
                }
                // Re-query the environment and checked facts: no rejected instance
                // or hidden Int completion may reappear through retained probes.
                assert_wrapper_effects(
                    &module,
                    if independent.is_empty() {
                        &["db"]
                    } else {
                        &["db", "fs"]
                    },
                    &source,
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 1, "{source}");
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "keep");
                assert_eq!(instance.params.as_slice(), &[Type::vec(Type::string())]);
                assert_eq!(instance.result, Type::vec(Type::string()));
                assert!(checked.row_calls.is_empty());
                assert!(checked.generic_values.is_empty());
            }
        }
    }
}

#[test]
fn joint_value_admission_rejects_direct_and_block_tail_selection() {
    for reference in ["noisy", "exported", "local"] {
        for value in [reference.to_owned(), format!("begin\n {reference}\n end")] {
            let source = format!(
                "{DECLARATIONS}fn consume<U, effect F>(f: fn(Int) -> Int effects [stdio], y: U) -> () effects [net]\n ()\nend\n\
                 pub fn sink = consume\nfn wrapper() -> ()\n let local = exported\n sink<Int>({value}, 1)\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_wrapper_effects(&module, &[], &source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "type.explicit_type_arguments");
            let checked = facts(&module, "wrapper");
            assert!(checked.generic.is_empty());
            assert!(checked.generic_values.is_empty());
        }
    }
}

#[test]
fn joint_value_admission_keeps_transparent_aliases_and_ordinary_selection() {
    for binders in ["<T, effect E>", "<T>"] {
        let selection = if binders == "<T>" {
            " let selected: fn(Int) -> Int effects [stdio] = local\n"
        } else {
            ""
        };
        let param = if binders == "<T>" { "T" } else { "Int" };
        let source = format!(
            "fn noisy{binders}(x: {param}) -> {param} effects [stdio]\n x\nend\n pub fn exported = noisy\n\
             fn consume<U, effect F>(x: Int, y: U) -> () effects [net]\n ()\nend\n\
             pub fn sink = consume\nfn wrapper() -> ()\n\
             sink<Int>(begin\n let alias = exported\n let local = ((alias))\n{selection}\
             local<Int>(0)\n end, 1)\n ()\nend\n\
             pub fn caller() -> ()\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_wrapper_effects(&module, &["net", "stdio"], &source);
        assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
        assert!(diagnostics.iter().all(|d| d.id == "effect.missing_public"));
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 2);
        assert_eq!(checked.generic_values.len(), usize::from(binders == "<T>"));
    }
    // Merely retaining a scheme never invokes its concrete effects.
    let source = format!(
        "{DECLARATIONS}fn wrapper() -> ()\n let alias = exported\n let local = ((alias))\n ()\nend\n pub fn caller() -> ()\n wrapper()\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_wrapper_effects(&module, &[], &source);
}

#[test]
fn joint_value_admission_has_bounded_rejection_work() {
    let work = [16, 32, 64].map(|count| {
        let source = value_rejection_source(count);
        let start = std::time::Instant::now();
        let parsed = parse(&SourceFile::new("main.veln", &source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let parse_time = start.elapsed();
        let start = std::time::Instant::now();
        let module = lower_surface_ast(&parsed.tree);
        let lower_time = start.elapsed();
        crate::aggregate_type_join::reset_work();
        let start = std::time::Instant::now();
        let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| {
            analyze_surface_module(&module)
        });
        let analyze_time = start.elapsed();
        let work = clones + crate::aggregate_type_join::take_work();
        assert_eq!(diagnostics.len(), count, "{diagnostics:#?}");
        assert!(diagnostics.iter().all(|d| d.id == "type.explicit_type_arguments"));
        assert_wrapper_effects(&module, &["db"], &source);
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), count);
        assert!(checked.generic.values().all(|i| i.target_name == "keep"
            && i.params.as_slice() == [Type::vec(Type::string())]
            && i.result == Type::vec(Type::string())));
        eprintln!("joint value rejection pairs={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={analyze_time:?}, work={work}");
        work
    });
    for pair in work.windows(2) {
        assert!(pair[1] <= pair[0] * 3, "{work:?}");
    }
}

fn value_rejection_source(count: usize) -> String {
    let mut source = format!(
        "{DECLARATIONS}fn consume<U, effect F>(x: Int, y: U) -> () effects [net]\n ()\nend\n\
         pub fn sink = consume\nfn wrapper() -> ()\n let local = exported\n"
    );
    for index in 0..count {
        source.push_str(&format!(
            " let xs{index} = []\n sink<Int>(begin\n\
             let f: fn(Int) -> Int effects [stdio] = local\n\
             identity<Vec<Int>>(xs{index})\n 0\n end, 1)\n\
             kept<String>(xs{index})\n let fixed{index}: Vec<String> = xs{index}\n"
        ));
    }
    source.push_str(" ()\nend\n");
    source
}
