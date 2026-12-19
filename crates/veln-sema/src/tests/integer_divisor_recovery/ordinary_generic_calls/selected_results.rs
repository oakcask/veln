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
        for (apply, first, second, outer, ids, operations) in [
            (
                "",
                0,
                0,
                0,
                vec![DIVISION, DIVISION, REMAINDER],
                &["x / 0", "y / 0", "n % 0"][..],
            ),
            (
                "<Bool>",
                0,
                0,
                0,
                vec![DIVISION, DIVISION, REMAINDER],
                &["x / 0", "y / 0", "n % 0"][..],
            ),
            (
                "",
                0,
                1,
                0,
                vec![DIVISION, REMAINDER],
                &["x / 0", "n % 0"][..],
            ),
            (
                "",
                1,
                0,
                0,
                vec![DIVISION, REMAINDER],
                &["y / 0", "n % 0"][..],
            ),
            (
                "",
                0,
                0,
                1,
                vec![DIVISION, DIVISION],
                &["x / 0", "y / 0"][..],
            ),
            ("", 1, 1, 1, vec![], &[][..]),
        ] {
            let case =
                format!("{kind}, type arguments {apply:?}, divisors {first}/{second}/{outer}");
            let arms = join
                .replace("FIRST", &format!("fixed_box{apply}(true, x / {first})"))
                .replace("SECOND", &format!("fixed_box{apply}(false, y / {second})"));
            let source = format!(
                "{DECLARATIONS}fn probe(flag: Bool, x: Int, y: Int) -> Int\n\
                 let saved = {arms}\n match saved\n Box(n) => n % {outer}\n end\nend\n"
            );
            let (_, diagnostics) = analyze(&source);
            check_diagnostics(
                &source,
                &case,
                &diagnostics,
                &ids,
                operations,
                &mut failures,
            );
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn transported_selection_cannot_supply_a_different_owner_impossible_tag_or_invalid_pattern() {
    const NEGATIVE_DECLARATIONS: &str = "\
        type Other\n Box(n: Int)\nend\n\
        type Choice\n Present(n: Int)\n Empty\nend\n\
        fn absent<T>(tag: T, n: Int) -> Choice::Empty\n Empty\nend\n\
        fn absent_field<T>(tag: T, n: Int) -> {b: Choice::Empty}\n {b: Empty}\nend\n\
        fn absent_box<T>(tag: T, n: Int) -> {b: Box}\n {b: Box(n)}\nend\n\
        type OtherResult<T>\n Ok(item: T)\nend\n\
        type Tagged<T>\n Value(item: T)\n Missing\nend\n\
        fn int_missing<T>(tag: T, n: Int) -> Tagged<Int>::Missing\n Missing\nend\n\
        fn bool_value<T>(tag: T, n: Int) -> Tagged<Bool>::Value\n Value(true)\nend\n";
    let mut failures = Vec::new();
    for (case, setup, selected, pattern, ids, operations) in [
        (
            "field wrong owner",
            "let saved = absent_box(true, x / 0)",
            "saved.b",
            "Other::Box(n)",
            &[DIVISION][..],
            &["x / 0"][..],
        ),
        (
            "field impossible tag",
            "let saved = absent_field(true, x / 0)",
            "saved.b",
            "Present(n)",
            &[DIVISION][..],
            &["x / 0"][..],
        ),
        (
            "field bad arity",
            "let saved = absent_box(true, x / 0)",
            "saved.b",
            "Box::Box(n, _)",
            &[DIVISION][..],
            &["x / 0"][..],
        ),
        (
            "Ok success wrong owner",
            "",
            "Ok(fixed_box(true, x / 0))?",
            "Other::Box(n)",
            &[DIVISION][..],
            &["x / 0"][..],
        ),
        (
            "Ok success impossible tag",
            "",
            "Ok(absent(true, x / 0))?",
            "Present(n)",
            &[DIVISION][..],
            &["x / 0"][..],
        ),
        (
            "Ok success bad arity",
            "",
            "Ok(fixed_box(true, x / 0))?",
            "Box::Box(n, _)",
            &[DIVISION][..],
            &["x / 0"][..],
        ),
        (
            "Err payload is not its contextual success",
            "",
            "Err(fixed_box(true, x / 0))?",
            "Box::Box(n)",
            &[DIVISION][..],
            &["x / 0"][..],
        ),
        (
            "lookalike Ok has a different owner",
            "",
            "OtherResult::Ok(fixed_box(true, x / 0))?",
            "Box::Box(n)",
            &[DIVISION, "type.inference_ambiguous", "type.mismatch"][..],
            &["x / 0"][..],
        ),
        (
            "same impossible arm tags",
            "let selected = if flag\n absent(true, x / 0)\n else\n absent(false, y / 0)\n end",
            "selected",
            "Present(n)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
        (
            "same arm types, wrong owner",
            "let selected = if flag\n fixed_box(true, x / 0)\n else\n fixed_box(false, y / 0)\n end",
            "selected",
            "Other::Box(n)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
        (
            "same arm types, bad arity",
            "let selected = if flag\n fixed_box(true, x / 0)\n else\n fixed_box(false, y / 0)\n end",
            "selected",
            "Box::Box(n, _)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
        (
            "branch arms cannot combine tags and owners",
            "let selected = if flag\n int_missing(true, x / 0)\n else\n bool_value(false, y / 0)\n end",
            "selected",
            "Value(n)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
    ] {
        let source = format!(
            "{DECLARATIONS}{NEGATIVE_DECLARATIONS}\
             pub fn probe(flag: Bool, x: Int, y: Int) -> Result<Int, Box>\n {setup}\n\
             Ok(match {selected}\n {pattern} => n % 0\n _ => 1\n end)\nend\n"
        );
        check_diagnostics(
            &source,
            case,
            &analyze(&source).1,
            ids,
            operations,
            &mut failures,
        );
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
            "{case}: expected IDs {ids:?}, got {:?}",
            diagnostic_ids(diagnostics)
        ));
    }
    check_divisor_spans(source, case, diagnostics, operations, failures);
}

#[test]
fn refused_nominal_transport_keeps_only_independent_runtime_facts() {
    let mut failures = Vec::new();
    let speculative = "begin\n let speculative: Vec<Int> = xs\n observe()\n end";
    for (route, setup, operations) in [
        (
            "field",
            format!(
                "let saved = fixed_field({speculative}, x / 0)\n match saved.b\n Box(n) => begin\n relay(n)\n keep(n)\n end\n end"
            ),
            &["x / 0"][..],
        ),
        (
            "success of Ok",
            format!(
                "match Ok(fixed_box({speculative}, x / 0))?\n Box(n) => begin\n relay(n)\n keep(n)\n end\n end"
            ),
            &["x / 0"][..],
        ),
        (
            "same written branch results",
            format!(
                "let saved = if flag\n fixed_box({speculative}, x / 0)\n else\n fixed_box(false, y / 0)\n end\n match saved\n Box(n) => begin\n relay(n)\n keep(n)\n end\n end"
            ),
            &["x / 0", "y / 0"][..],
        ),
    ] {
        let source = format!(
            "{DECLARATIONS}fn fixed_field<T>(tag: T, n: Int) -> {{b: Box}} effects [net]\n {{b: Box(n)}}\nend\n\
             fn empty<T>() -> Vec<T>\n []\nend\n\
             fn relay(value)\n value\nend\n\
             fn probe(flag: Bool, x: Int, y: Int) -> Result<(), String>\n let xs = empty()\n {setup}\n\
             let actual: Vec<Bool> = xs\n relay(true)\n keep(true)\n Ok(())\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        check_diagnostics(
            &source,
            route,
            &diagnostics,
            &vec![DIVISION; operations.len()],
            operations,
            &mut failures,
        );
        let relay = fixture.environment.function("relay").unwrap();
        let instances = sorted(
            facts(&fixture, "probe")
                .generic
                .values()
                .map(|instance| {
                    (
                        instance.target_name.as_str(),
                        instance.ordinary_arguments[0].render(),
                    )
                })
                .collect(),
        );
        let observed = (
            relay.params.as_slice(),
            &relay.return_type,
            instances,
            sorted(effects(&fixture, "probe")),
        );
        let expected = (
            &[Type::bool()][..],
            &Type::bool(),
            vec![("empty", "Bool".to_owned()), ("keep", "Bool".to_owned())],
            vec!["fs", "time"],
        );
        if observed != expected {
            failures.push(format!(
                "{route}: expected {expected:?}, got {observed:?}\n{source}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
