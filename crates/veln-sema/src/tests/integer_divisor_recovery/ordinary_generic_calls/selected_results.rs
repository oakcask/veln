mod refused_transport;

use super::constructor_paths::check_divisor_spans;
use super::*;

const DIVISION: &str = "type.division_by_zero";
const REMAINDER: &str = "type.remainder_by_zero";

#[test]
fn fixed_generic_nominal_results_survive_field_and_success_projections() {
    let mut failures = Vec::new();
    for (route, result, body, probe_result, setup, spellings) in [
        (
            "field",
            "{b: Box}",
            "{b: Box(required)}",
            "Int",
            "let saved = fixed_selectedAPPLY(true, x / ARG)\n let Box(n) = saved.b\n n % USE",
            &["", "<Bool>"][..],
        ),
        (
            "field beside an unused callable",
            "{b: Box, unused: fn() -> Int effects [time]}",
            "{b: Box(required), unused: one}",
            "Int",
            "let saved = fixed_selectedAPPLY(true, x / ARG)\n let Box(n) = saved.b\n n % USE",
            &["", "<Bool>"][..],
        ),
        (
            "success of Ok",
            "Box",
            "Box(required)",
            "Result<Int, String>",
            "Ok(match Ok(fixed_selectedAPPLY(true, x / ARG))?\n Box(n) => n % USE\n end)",
            &["", "<Bool>"][..],
        ),
        (
            "success then field",
            "{b: Box}",
            "{b: Box(required)}",
            "Result<Int, String>",
            "Ok(match (Ok(fixed_selectedAPPLY(true, x / ARG))?).b\n Box(n) => n % USE\n end)",
            &[""][..],
        ),
    ] {
        for apply in spellings {
            for (argument, outer, ids, operations) in [
                (0, 0, &[DIVISION, REMAINDER][..], &["x / 0", "n % 0"][..]),
                (1, 0, &[REMAINDER][..], &["n % 0"][..]),
                (0, 1, &[DIVISION][..], &["x / 0"][..]),
                (1, 1, &[][..], &[][..]),
            ] {
                let case =
                    format!("{route}, type arguments {apply:?}, divisors {argument}/{outer}");
                let setup = setup
                    .replace("APPLY", apply)
                    .replace("ARG", &argument.to_string())
                    .replace("USE", &outer.to_string());
                let source = format!(
                    "{DECLARATIONS}fn fixed_selected<T>(tag: T, required: Int) -> {result}\n {body}\nend\n\
                     pub fn probe(x: Int) -> {probe_result}\n {setup}\nend\n"
                );
                let (_, diagnostics) = analyze(&source);
                check_diagnostics(&source, &case, &diagnostics, ids, operations, &mut failures);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn both_if_and_match_preserve_same_written_nominal_results() {
    let mut failures = Vec::new();
    for (kind, join) in [
        ("if", "if flag\n FIRST\n else\n SECOND\n end"),
        (
            "match",
            "match flag\n true => FIRST\n false => SECOND\n end",
        ),
    ] {
        for (route, wrapper, probe_result, tail) in [
            (
                "nominal",
                "VALUE",
                "Int",
                "match saved\n Box(n) => n % USE\n end",
            ),
            (
                "record field",
                "{b: VALUE}",
                "Int",
                "match saved.b\n Box(n) => n % USE\n end",
            ),
            (
                "Ok success",
                "Ok(VALUE)",
                "Result<Int, String>",
                "Ok(match saved?\n Box(n) => n % USE\n end)",
            ),
        ] {
            for (apply, first, second, outer, ids, operations) in [
                (
                    "",
                    0,
                    0,
                    0,
                    &[DIVISION, DIVISION, REMAINDER][..],
                    &["x / 0", "y / 0", "n % 0"][..],
                ),
                (
                    "<Bool>",
                    0,
                    0,
                    0,
                    &[DIVISION, DIVISION, REMAINDER][..],
                    &["x / 0", "y / 0", "n % 0"][..],
                ),
                (
                    "",
                    0,
                    1,
                    0,
                    &[DIVISION, REMAINDER][..],
                    &["x / 0", "n % 0"][..],
                ),
                (
                    "",
                    1,
                    0,
                    0,
                    &[DIVISION, REMAINDER][..],
                    &["y / 0", "n % 0"][..],
                ),
                (
                    "",
                    0,
                    0,
                    1,
                    &[DIVISION, DIVISION][..],
                    &["x / 0", "y / 0"][..],
                ),
                ("", 1, 1, 1, &[][..], &[][..]),
            ] {
                let case = format!(
                    "{kind} then {route}, type arguments {apply:?}, divisors {first}/{second}/{outer}"
                );
                eprintln!("{case}");
                let first =
                    wrapper.replace("VALUE", &format!("fixed_box{apply}(true, x / {first})"));
                let second =
                    wrapper.replace("VALUE", &format!("fixed_box{apply}(false, y / {second})"));
                let arms = join.replace("FIRST", &first).replace("SECOND", &second);
                let tail = tail.replace("USE", &outer.to_string());
                let source = format!(
                    "{DECLARATIONS}fn probe(flag: Bool, x: Int, y: Int) -> {probe_result}\n\
                     let saved = {arms}\n {tail}\nend\n"
                );
                let (_, diagnostics) = analyze(&source);
                check_diagnostics(&source, &case, &diagnostics, ids, operations, &mut failures);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_join_keeps_agreement_at_selected_paths() {
    let mut failures = Vec::new();
    for (case, left, right, path, ids, operations) in [
        (
            "shared b field inside Ok, different unused fields",
            "let arm = fixed_box(true, x / 0)\n Ok({unused: arm, b: arm})",
            "Ok({unused: (), b: fixed_box(false, y / 0)})",
            "(saved?).b",
            &[DIVISION, DIVISION, REMAINDER][..],
            &["x / 0", "y / 0", "n % 0"][..],
        ),
        (
            "written and constructed records share b",
            "fixed_record_box(true, x / 0)",
            "{b: fixed_box(false, y / 0), keep: 1}",
            "saved.b",
            &[DIVISION, DIVISION, REMAINDER][..],
            &["x / 0", "y / 0", "n % 0"][..],
        ),
        (
            "partial record can use its written b",
            "fixed_record_box(true, x / 0)",
            "{b: missing, keep: 1}",
            "saved.b",
            &[DIVISION, "name.unresolved", REMAINDER][..],
            &["x / 0", "n % 0"][..],
        ),
        (
            "written Result and constructed Ok share their success type",
            "fixed_result(true, x / 0)",
            "Ok(fixed_box(false, y / 0))",
            "saved?",
            &[DIVISION, DIVISION, REMAINDER][..],
            &["x / 0", "y / 0", "n % 0"][..],
        ),
    ] {
        for reverse in [false, true] {
            let (left, right) = if reverse {
                (right, left)
            } else {
                (left, right)
            };
            let source = format!(
                "{DECLARATIONS}fn fixed_record_box<T>(tag: T, n: Int) -> {{b: Box, keep: Int}}\n \
                 {{b: Box(n), keep: 1}}\nend\n\
                 fn fixed_result<T>(tag: T, n: Int) -> Result<Box, String>\n Ok(Box(n))\nend\n\
                 fn probe(flag: Bool, x: Int, y: Int) -> Result<Int, String>\n \
                 let saved = if flag\n {left}\n else\n {right}\n end\n \
                 Ok(match {path}\n Box(n) => n % 0\n end)\nend\n"
            );
            let mut ids = ids.to_vec();
            if reverse {
                ids.swap(0, 1);
            }
            let mut operations = operations.to_vec();
            if reverse && operations.len() == 3 {
                operations.swap(0, 1);
            }
            check_diagnostics(
                &source,
                &format!("{case}, reverse={reverse}"),
                &analyze(&source).1,
                &ids,
                &operations,
                &mut failures,
            );
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn check_diagnostics(
    source: &str,
    case: &str,
    diagnostics: &[Diagnostic],
    ids: &[&str],
    operations: &[&str],
    failures: &mut Vec<String>,
) {
    if diagnostic_ids(diagnostics) != ids {
        failures.push(format!(
            "{case}: expected IDs {ids:?}, got {:?}\n{source}",
            diagnostic_ids(diagnostics)
        ));
    }
    check_divisor_spans(source, case, diagnostics, operations, failures);
}

#[test]
fn conflicting_written_types_do_not_reappear_after_an_outer_join() {
    let mut failures = Vec::new();
    for (route, int_type, int_value, bool_type, bool_value, probe_type, tail) in [
        (
            "field",
            "{n: Int}",
            "{n: n}",
            "{n: Bool}",
            "{n: true}",
            "Int",
            "value.n % 0",
        ),
        (
            "success",
            "Result<Int, String>",
            "Ok(n)",
            "Result<Bool, String>",
            "Ok(true)",
            "Result<Int, String>",
            "Ok(value? % 0)",
        ),
        (
            "callable",
            "{f: fn() -> Int}",
            "{f: one}",
            "{f: fn() -> Bool}",
            "{f: yes}",
            "Int",
            "let f = value.f\n f() % 0",
        ),
    ] {
        for reverse in [false, true] {
            for enclosing in [false, true] {
                let (first, second) = if reverse {
                    ("fixed_bool", "fixed_int")
                } else {
                    ("fixed_int", "fixed_bool")
                };
                let inner =
                    format!("if flag\n {first}(true, x / 0)\n else\n {second}(false, y / 0)\n end");
                let (joined, operations) = if enclosing {
                    (
                        format!("if flag\n {inner}\n else\n fixed_int(true, z / 0)\n end"),
                        &["x / 0", "y / 0", "z / 0"][..],
                    )
                } else {
                    (inner, &["x / 0", "y / 0"][..])
                };
                let source = format!(
                    "fn one() -> Int\n 1\nend\nfn yes() -> Bool\n true\nend\n\
                     fn fixed_int<T>(tag: T, n: Int) -> {int_type}\n {int_value}\nend\n\
                     fn fixed_bool<T>(tag: T, n: Int) -> {bool_type}\n {bool_value}\nend\n\
                     pub fn probe(flag: Bool, x: Int, y: Int, z: Int) -> {probe_type}\n\
                     let value = {joined}\n {tail}\nend\n"
                );
                check_divisor_spans(
                    &source,
                    &format!("{route}, reverse={reverse}, enclosing={enclosing}"),
                    &analyze(&source).1,
                    operations,
                    &mut failures,
                );
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn written_int_fallback_distinguishes_context_from_an_ordinary_type() {
    let mut failures = Vec::new();
    for (route, fixed_type, value, probe_type, tail, second, reaches_zero) in [
        (
            "scalar, no evidence",
            "Int",
            "n",
            "Int",
            "saved % 0",
            "missing",
            true,
        ),
        (
            "scalar, ordinary Int",
            "Int",
            "n",
            "Int",
            "saved % 0",
            "x",
            true,
        ),
        (
            "scalar, ordinary Bool",
            "Int",
            "n",
            "Int",
            "saved % 0",
            "false",
            false,
        ),
        (
            "success, contextual Int",
            "Result<Int, String>",
            "Ok(n)",
            "Result<Int, String>",
            "Ok(saved? % 0)",
            "Ok(true)",
            true,
        ),
        (
            "success, ordinary Int",
            "Result<Int, String>",
            "Ok(n)",
            "Result<Int, String>",
            "Ok(saved? % 0)",
            "Ok(42)",
            true,
        ),
        (
            "success, ordinary Bool",
            "Result<Int, String>",
            "Ok(n)",
            "Result<Int, String>",
            "Ok(saved? % 0)",
            "other",
            false,
        ),
    ] {
        for reverse in [false, true] {
            // Use the operator's expectation at the join rather than relying
            // on a later binding use to supply the same recovery type.
            let first = "fixed(true, x / 0)";
            let (left, right) = if reverse {
                (second, first)
            } else {
                (first, second)
            };
            let join = format!("(if flag\n {left}\n else\n {right}\n end)");
            let body = tail.replace("saved", &join);
            let source = format!(
                "fn fixed<T>(tag: T, n: Int) -> {fixed_type}\n {value}\nend\n\
                 pub fn probe(flag: Bool, x: Int, other: Result<Bool, String>) -> {probe_type}\n\
                 {body}\nend\n"
            );
            let mut operations = vec!["x / 0"];
            // `check_divisor_spans` also checks the entire operation span.
            let operation = tail
                .trim_start_matches("Ok(")
                .trim_end_matches(')')
                .replace("saved", &join);
            if reaches_zero {
                operations.push(&operation);
            }
            check_divisor_spans(
                &source,
                &format!("{route}, reverse={reverse}"),
                &analyze(&source).1,
                &operations,
                &mut failures,
            );
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
