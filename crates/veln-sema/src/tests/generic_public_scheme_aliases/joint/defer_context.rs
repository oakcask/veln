use super::argument_admission::assert_effects;
use super::*;

const DECLARATIONS: &str = "fn consume<T, effect E>(value: T) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
    fn identity<T>(value: T) -> T\n value\nend\n\
    fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n\
    fn argument() -> () effects [fs]\n ()\nend\n";

#[test]
fn joint_outer_defer_rejects_propagation_and_nested_defer_without_committing() {
    for (statement, id) in [
        (
            "let result: Result<Int, String> = Ok(1)\n let value = result?",
            "defer.propagation",
        ),
        ("defer\n ()\n end", "defer.nested"),
    ] {
        for region in [
            statement.to_string(),
            format!("begin\n {statement}\n ()\n end"),
            format!("if true\n {statement}\n ()\n else\n ()\n end"),
            format!("match true\n true => begin\n {statement}\n ()\n end\n false => ()\n end"),
        ] {
            assert_outer_defer(&region, Some(id));
        }
    }
}

#[test]
fn joint_outer_defer_keeps_legal_calls_and_restores_the_following_scope() {
    for statement in [
        "let value = 1",
        "begin\n let result: Result<Int, String> = Ok(1)\n let value = result\n ()\n end",
        "if true\n ()\n else\n ()\n end",
        "match true\n true => ()\n false => ()\n end",
    ] {
        assert_outer_defer(statement, None);
    }
}

fn assert_outer_defer(statement: &str, rejection: Option<&str>) {
    for (setup, consume, keep) in [
        ("", "consume", "keep"),
        ("", "sink", "kept"),
        ("let local = sink\n let later = kept", "local", "later"),
    ] {
        let completion = if rejection.is_some() { "Int" } else { "String" };
        let source = format!(
            "{DECLARATIONS}fn wrapper() -> Result<(), String>\n {setup}\n let xs = []\n\
             defer\n {consume}<Int>(begin\n argument()\n {statement}\n\
             identity<Vec<{completion}>>(xs)\n 0\n end)\n ()\n end\n\
             let restored: Result<Vec<String>, String> = Ok(xs)\n\
             {keep}<String>(restored?)\n let fixed: Vec<String> = xs\n Ok(())\nend\n\
             pub fn caller() -> Result<(), String>\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        let effects: &[&str] = if rejection.is_some() {
            &["db", "fs"]
        } else {
            &["db", "fs", "net"]
        };
        assert_effects(&module, effects, &source);
        assert_eq!(
            diagnostics.len(),
            effects.len() + usize::from(rejection.is_some()),
            "{source}\n{diagnostics:#?}"
        );
        if let Some(id) = rejection {
            assert_eq!(
                diagnostics.iter().filter(|d| d.id == id).count(),
                1,
                "{source}\n{diagnostics:#?}"
            );
        }
        assert!(
            diagnostics
                .iter()
                .all(|d| d.id == "effect.missing_public" || Some(d.id.as_str()) == rejection),
            "{source}\n{diagnostics:#?}"
        );
        let checked = facts(&module, "wrapper");
        assert_eq!(
            checked
                .generic
                .values()
                .filter(|i| i.target_name == "consume")
                .count(),
            usize::from(rejection.is_none()),
            "{source}"
        );
        let later = checked
            .generic
            .values()
            .find(|i| i.target_name == "keep")
            .unwrap();
        assert_eq!(
            later.params.as_slice(),
            &[Type::vec(Type::string())],
            "{source}"
        );
        assert!(checked.row_calls.is_empty(), "{source}");
    }
}

#[test]
fn joint_outer_defer_context_reaches_queries_without_pending_captures() {
    for callee in ["consume", "sink", "local"] {
        for (statement, id) in [
            (
                "let result: Result<Int, String> = Ok(1)\n let value = result?",
                "defer.propagation",
            ),
            ("defer\n ()\n end", "defer.nested"),
            ("let value = 1", ""),
        ] {
            // The wrapper deliberately omits its return annotation. There is
            // no incomplete local to force the capture-completion query path.
            let source = format!(
                "{DECLARATIONS}fn wrapper()\n let local = sink\n defer\n\
                 {callee}<Int>(begin\n argument()\n {statement}\n 0\n end)\n ()\n end\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let effects: &[&str] = if id.is_empty() {
                &["fs", "net"]
            } else {
                &["fs"]
            };
            assert_effects(&module, effects, &source);
            assert_eq!(
                diagnostics.len(),
                effects.len() + usize::from(!id.is_empty()),
                "{source}\n{diagnostics:#?}"
            );
            if !id.is_empty() {
                assert_eq!(
                    diagnostics.iter().filter(|d| d.id == id).count(),
                    1,
                    "{source}\n{diagnostics:#?}"
                );
            }
            assert_eq!(
                facts(&module, "wrapper").generic.len(),
                usize::from(id.is_empty()),
                "{source}"
            );
        }
    }
}

#[test]
fn joint_outer_defer_does_not_enter_the_callback_functions_cleanup_scope() {
    for callee in ["invoke", "renamed", "local"] {
        for callback_return in ["", " -> Result<Int, String>"] {
            let source = format!(
                "fn invoke<T, effect E>(f: fn(T) -> Result<T, String> effects [...E], value: T) -> () effects [net, ...E]\n\
                 f(value)\n ()\nend\npub fn renamed = invoke\n\
                 fn callback(value: Int){callback_return} effects [db]\n\
                 defer\n ()\n end\n let result: Result<Int, String> = Ok(value)\n let answer: Result<Int, String> = Ok(result?)\n answer\nend\n\
                 fn argument() -> Int effects [fs]\n 1\nend\n\
                 fn wrapper() -> ()\n let local = renamed\n defer\n\
                 {callee}<Int>(callback, argument())\n ()\n end\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_effects(&module, &["db", "fs", "net"], &source);
            assert_eq!(diagnostics.len(), 3, "{source}\n{diagnostics:#?}");
            assert!(
                diagnostics.iter().all(|d| d.id == "effect.missing_public"),
                "{source}\n{diagnostics:#?}"
            );
            assert_eq!(facts(&module, "wrapper").generic.len(), 1, "{source}");
        }
    }
}
