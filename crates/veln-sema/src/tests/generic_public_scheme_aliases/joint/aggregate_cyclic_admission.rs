use super::*;

const SUPPORT: &str = "pub effect Other\n value() -> Int\nend\n\
    fn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\n\
    fn evaluate() -> () effects [fs]\n ()\nend\n";

#[derive(Clone, Copy, Debug)]
enum Aggregate {
    Record,
    List,
    NestedRecord,
    Nested,
}

const AGGREGATES: [Aggregate; 4] = [
    Aggregate::Record,
    Aggregate::List,
    Aggregate::NestedRecord,
    Aggregate::Nested,
];

impl Aggregate {
    fn argument(self, bound: &str) -> (String, &'static str) {
        let callback = format!("fn() -> Int effects [{bound}]");
        match self {
            Self::Record => (format!("{{cb: {callback}}}"), "{cb: callback}"),
            Self::List => (format!("Vec<{callback}>"), "[callback]"),
            Self::NestedRecord => (
                format!("{{outer: {{cb: {callback}}}}}"),
                "{outer: {cb: callback}}",
            ),
            // Exercise record -> list -> record, rather than repeating only
            // one aggregate path to the monomorphic function value.
            Self::Nested => (
                format!("{{items: Vec<{{cb: {callback}}}>}}"),
                "{items: [{cb: callback}]}",
            ),
        }
    }

    fn ty(self, effects: &[&str]) -> Type {
        let callback = Type::Function {
            params: vec![].into(),
            variadic: None,
            return_type: Box::new(Type::int()),
            effects: effects.iter().map(|s| (*s).to_owned()).collect(),
        };
        match self {
            Self::Record => Type::Record(vec![("cb".into(), callback)]),
            Self::List => Type::vec(callback),
            Self::NestedRecord => Type::Record(vec![(
                "outer".into(),
                Type::Record(vec![("cb".into(), callback)]),
            )]),
            Self::Nested => Type::Record(vec![(
                "items".into(),
                Type::vec(Type::Record(vec![("cb".into(), callback)])),
            )]),
        }
    }
}

fn source(callback: &str, wrapper: &str, reverse: bool) -> String {
    format!(
        "{SUPPORT}{}{}pub fn caller() -> Int\n wrapper()\nend\n",
        if reverse { wrapper } else { callback },
        if reverse { callback } else { wrapper },
    )
}

fn signature_effects(environment: &TypeEnvironment, name: &str) -> Vec<String> {
    let signature = environment.function(name).unwrap();
    assert_eq!(signature.return_type, Type::int(), "{name}");
    assert!(signature.params.is_empty(), "{name}");
    let mut effects = signature.effects.clone();
    effects.sort();
    effects
}

#[test]
fn aggregate_cycles_reject_without_publishing_invocation_or_instance() {
    for aggregate in AGGREGATES {
        for callee in ["consume", "sink", "local"] {
            for reverse in [false, true] {
                let (ty, value) = aggregate.argument("Other");
                let wrapper = format!(
                    "fn wrapper() -> Int\n let local = ((sink))\n {callee}<{ty}>({value})\n 1\nend\n"
                );
                let source = source("fn callback() -> Int\n wrapper()\nend\n", &wrapper, reverse);
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "type.mismatch", "{source}");
                let env = TypeEnvironment::from_module(&module);
                for name in ["wrapper", "callback", "caller"] {
                    assert!(signature_effects(&env, name).is_empty(), "{name}: {source}");
                }
                let checked = facts(&module, "wrapper");
                assert!(checked.generic.is_empty(), "{source}");
                assert!(checked.generic_values.is_empty());
                assert!(checked.row_calls.is_empty());
            }
        }
    }
}

#[test]
fn aggregate_cycles_keep_widening_written_and_independent_effects() {
    for aggregate in AGGREGATES {
        for callee in ["consume", "sink", "local"] {
            for reverse in [false, true] {
                for (bound, written, argument, later, rejected, expected) in [
                    ("Other, net", "", "", "", false, vec!["net"]),
                    ("Other", " effects [net]", "", "", true, vec!["net"]),
                    ("Other, fs", "", "evaluate()", "", true, vec!["fs"]),
                    (
                        "Other",
                        "",
                        "",
                        "let later: String = sink<String>(\"later\")",
                        true,
                        vec!["net"],
                    ),
                ] {
                    let (ty, value) = aggregate.argument(bound);
                    let wrapper = format!(
                        "fn wrapper() -> Int{written}\n let local = ((sink))\n \
                         {callee}<{ty}>(begin\n {argument}\n {value}\n end)\n {later}\n 1\nend\n"
                    );
                    let source =
                        source("fn callback() -> Int\n wrapper()\nend\n", &wrapper, reverse);
                    let (module, diagnostics) = analyze(&source);
                    assert_aggregate_cycle_diagnostics(
                        &diagnostics,
                        rejected,
                        expected[0],
                        &source,
                    );
                    let env = TypeEnvironment::from_module(&module);
                    for name in ["wrapper", "callback", "caller"] {
                        assert_eq!(signature_effects(&env, name), expected, "{name}: {source}");
                    }
                    let checked = facts(&module, "wrapper");
                    assert_eq!(
                        checked.generic.len(),
                        usize::from(!rejected || !later.is_empty()),
                        "{source}"
                    );
                    // Written effects retain net but never certify the rejected
                    // aggregate call; only the widened or later call is checked.
                    if !rejected || !later.is_empty() {
                        let instance = checked.generic.values().next().unwrap();
                        assert_eq!(instance.target_name, "consume");
                        let expected_type = if later.is_empty() {
                            aggregate.ty(&["Other", "net"])
                        } else {
                            Type::string()
                        };
                        assert_eq!(
                            instance.params.as_slice(),
                            std::slice::from_ref(&expected_type)
                        );
                        assert_eq!(instance.result, expected_type);
                    }
                    assert!(checked.generic_values.is_empty());
                    assert!(checked.row_calls.is_empty());
                }
            }
        }
    }
}

fn assert_aggregate_cycle_diagnostics(
    diagnostics: &[veln_diagnostics::Diagnostic],
    rejected: bool,
    expected_effect: &str,
    source: &str,
) {
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "type.mismatch")
            .count(),
        usize::from(rejected),
        "{source}\n{diagnostics:#?}"
    );
    // The public caller deliberately omits the retained effect.
    // No other diagnostic may hide a lost independent effect.
    let missing = diagnostics
        .iter()
        .filter(|d| d.id == "effect.missing_public")
        .collect::<Vec<_>>();
    assert_eq!(missing.len(), 1, "{source}\n{diagnostics:#?}");
    assert!(
        missing[0]
            .message
            .contains(&format!("`{}`", expected_effect))
    );
    assert_eq!(
        diagnostics.len(),
        usize::from(rejected) + 1,
        "{source}\n{diagnostics:#?}"
    );
}

#[test]
fn aggregate_cycles_roll_back_nested_completion_then_accept_a_different_instance() {
    for aggregate in AGGREGATES {
        for callee in ["consume", "sink", "local"] {
            for reverse in [false, true] {
                let (ty, value) = aggregate.argument("Other, fs, db");
                let wrapper = format!(
                    "fn wrapper() -> Int\n let local = ((sink))\n let xs = []\n \
                     {callee}<{ty}>(begin\n evaluate()\n let alias = xs\n \
                     identity<Vec<Int>>(alias)\n {value}\n end)\n \
                     let good: Vec<String> = kept<String>(xs)\n let fixed: Vec<String> = xs\n 1\nend\n"
                );
                let source = format!(
                    "fn identity<T, effect E>(x: T) -> T\n x\nend\n\
                     fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n{}",
                    source("fn callback() -> Int\n wrapper()\nend\n", &wrapper, reverse)
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 3, "{source}\n{diagnostics:#?}");
                assert_eq!(
                    diagnostics
                        .iter()
                        .filter(|d| d.id == "type.mismatch")
                        .count(),
                    1,
                    "{diagnostics:#?}"
                );
                assert_eq!(
                    diagnostics
                        .iter()
                        .filter(|d| d.id == "effect.missing_public")
                        .count(),
                    2,
                    "{diagnostics:#?}"
                );
                let env = TypeEnvironment::from_module(&module);
                for name in ["wrapper", "callback", "caller"] {
                    assert_eq!(
                        signature_effects(&env, name),
                        ["db", "fs"],
                        "{name}: {source}"
                    );
                }
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 1, "{source}");
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "keep");
                assert_eq!(instance.params.as_slice(), &[Type::vec(Type::string())]);
                assert_eq!(instance.result, Type::vec(Type::string()));
                assert!(checked.generic_values.is_empty());
                assert!(checked.row_calls.is_empty());
            }
        }
    }
}

#[test]
fn aggregate_cycles_accept_widened_rows_and_commit_nested_completion() {
    for aggregate in AGGREGATES {
        for callee in ["consume", "sink", "local"] {
            for reverse in [false, true] {
                for written in ["", " effects [net]"] {
                    let (ty, value) = aggregate.argument("Other, db, net");
                    let wrapper = format!(
                        "fn wrapper() -> Int{written}\n let local = ((sink))\n let xs = []\n \
                         {callee}<{ty}>(begin\n let alias = xs\n \
                         identity<Vec<Int>>(alias)\n {value}\n end)\n \
                         let good: Vec<Int> = kept<Int>(xs)\n let fixed: Vec<Int> = xs\n 1\nend\n"
                    );
                    let source = format!(
                        "fn identity<T, effect E>(x: T) -> T\n x\nend\n\
                         fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n{}",
                        source("fn callback() -> Int\n wrapper()\nend\n", &wrapper, reverse)
                            .replace(
                                "pub fn caller() -> Int\n",
                                "pub fn caller() -> Int effects [db, net]\n"
                            )
                    );
                    let (module, diagnostics) = analyze(&source);
                    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                    let env = TypeEnvironment::from_module(&module);
                    for name in ["wrapper", "callback", "caller"] {
                        assert_eq!(
                            signature_effects(&env, name),
                            ["db", "net"],
                            "{name}: {source}"
                        );
                    }
                    let checked = facts(&module, "wrapper");
                    assert_eq!(checked.generic.len(), 3, "{source}");
                    for owner in ["identity", "keep", "consume"] {
                        let instance = checked
                            .generic
                            .values()
                            .find(|i| i.target_name == owner)
                            .unwrap();
                        let ty = if owner == "consume" {
                            aggregate.ty(&["Other", "db", "net"])
                        } else {
                            Type::vec(Type::int())
                        };
                        assert_eq!(instance.params.as_slice(), std::slice::from_ref(&ty));
                        assert_eq!(instance.result, ty);
                    }
                    assert!(checked.generic_values.is_empty());
                    assert!(checked.row_calls.is_empty());
                    let lowered = lower_checked_surface_module(&module);
                    assert!(
                        lowered.diagnostics.is_empty(),
                        "{source}\n{:#?}",
                        lowered.diagnostics
                    );
                    assert!(lowered.core.is_some());
                    assert!(lowered.ir.is_some());
                }
            }
        }
    }
}
