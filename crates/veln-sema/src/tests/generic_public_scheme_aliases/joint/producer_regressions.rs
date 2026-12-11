use super::argument_admission::assert_effects;
use super::*;

// Admission must carry refusal from the producer, independently of its recovery
// type, and roll back only the rejected invocation's tentative completion.
pub(super) fn assert_producer_admission(
    statement: &str,
    return_type: &str,
    diagnostic: Option<&str>,
) {
    for callee in ["consume", "sink", "local"] {
        let setup = if callee == "local" {
            "let local = sink"
        } else {
            ""
        };
        let completion = if diagnostic.is_some() {
            "Int"
        } else {
            "String"
        };
        let tail = if return_type.starts_with("Result") {
            "Ok(())"
        } else {
            "()"
        };
        // In the operand-effect controls, fs must come from the operand itself.
        let argument = if statement.contains("argument()") {
            ""
        } else {
            "argument()"
        };
        let source = format!(
            "fn consume<T, effect E>(value: T) -> () effects [net]\n ()\nend\n\
             pub fn sink = consume\nfn identity<T>(value: T) -> T\n value\nend\n\
             fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n\
             fn argument() -> () effects [fs]\n ()\nend\n\
             fn wrapper() -> {return_type}\n {setup}\n let xs = []\n\
             {callee}<Int>(begin\n {argument}\n {statement}\n identity<Vec<{completion}>>(xs)\n 0\n end)\n\
             kept<String>(xs)\n let fixed: Vec<String> = xs\n {tail}\nend\n\
             pub fn caller() -> {return_type}\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        let effects: &[&str] = if diagnostic.is_some() {
            &["db", "fs"]
        } else {
            &["db", "fs", "net"]
        };
        assert_effects(&module, effects, &source);
        let primary = diagnostics
            .iter()
            .filter(|d| d.id != "effect.missing_public")
            .collect::<Vec<_>>();
        assert_eq!(
            primary.len(),
            usize::from(diagnostic.is_some()),
            "{source}\n{diagnostics:#?}"
        );
        if let Some(id) = diagnostic {
            assert_eq!(primary[0].id, id, "{source}\n{diagnostics:#?}");
        }
        assert_eq!(
            diagnostics.len(),
            effects.len() + primary.len(),
            "{source}\n{diagnostics:#?}"
        );
        let checked = facts(&module, "wrapper");
        assert_eq!(
            checked
                .generic
                .values()
                .filter(|i| i.target_name == "consume")
                .count(),
            usize::from(diagnostic.is_none()),
            "{source}"
        );
        let keep = checked
            .generic
            .values()
            .find(|i| i.target_name == "keep")
            .unwrap();
        assert_eq!(
            keep.params.as_slice(),
            &[Type::vec(Type::string())],
            "{source}"
        );
        assert!(checked.row_calls.is_empty());
    }
}

#[test]
fn joint_producers_refuse_literal_zero_remainder_and_out_of_range_shifts() {
    for (expr, diagnostic) in [
        ("1 % 0", "type.remainder_by_zero"),
        ("1 % -0", "type.remainder_by_zero"),
        ("begin\n argument()\n 1\n end % 0", "type.remainder_by_zero"),
        ("1 << 64", "type.invalid_shift_count"),
        ("1 << -1", "type.invalid_shift_count"),
        ("1 >> 64", "type.invalid_shift_count"),
        ("1 >>> -1", "type.invalid_shift_count"),
        (
            "begin\n argument()\n 1\n end << 64",
            "type.invalid_shift_count",
        ),
    ] {
        assert_producer_admission(&format!("let value = {expr}"), "()", Some(diagnostic));
    }
}

#[test]
fn joint_producers_keep_valid_and_computed_operator_contracts() {
    for statement in [
        "let value = 1 % 1",
        "let value = 1 << 63",
        "let value = 1 << 0",
        "let value = 1 >> 63",
        "let value = 1 >>> 0",
        "let divisor = 0\n let value = 1 % divisor",
        "let count = 64\n let value = 1 << count",
        "let count = -1\n let value = 1 >>> count",
    ] {
        assert_producer_admission(statement, "()", None);
    }
}

#[test]
fn joint_producers_refuse_incompatible_enclosing_result_errors() {
    for statement in [
        "let r: Result<Int, String> = Ok(1)\n let value = r?",
        "let r: Result<Int, String>::Ok = Ok(1)\n let value = r?",
        "let r: Result<Int, String>::Err = Err(\"bad\")\n let value = r?",
        "let r: Result<Int, String> = Ok(1)\n let value = begin\n argument()\n r\n end?",
    ] {
        assert_producer_admission(statement, "Result<(), Int>", Some("type.mismatch"));
    }
}

#[test]
fn joint_producers_keep_compatible_result_and_non_result_propagation() {
    for return_type in ["Result<(), String>", "()"] {
        assert_producer_admission(
            "let r: Result<Int, String> = Ok(1)\n let value = r?",
            return_type,
            None,
        );
    }
}

#[test]
fn joint_producers_refuse_invalid_discarded_annotations() {
    for statement in [
        "let _: Vec<Int, String> = [1]",
        "let value: Vec<Int, String> = [1]",
        "let _: Vec<Option<Int, String>> = [Some(1)]",
    ] {
        assert_producer_admission(statement, "()", Some("type.invalid_annotation"));
    }
}

#[test]
fn joint_producers_refuse_contextless_discarded_constructors() {
    for statement in ["let _ = None", "None", "let _ = begin\n None\n end"] {
        assert_producer_admission(statement, "()", Some("type.inference_ambiguous"));
    }
}

#[test]
fn joint_producers_keep_valid_wildcard_annotations_and_later_local_completion() {
    for statement in [
        "let _: Vec<Int> = [1]",
        "let _: Option<Int> = None",
        "let pending = None\n let fixed: Option<Int> = pending",
        "let pending = []\n let fixed: Vec<Int> = pending",
        "let _ = []",
    ] {
        assert_producer_admission(statement, "()", None);
    }
}
