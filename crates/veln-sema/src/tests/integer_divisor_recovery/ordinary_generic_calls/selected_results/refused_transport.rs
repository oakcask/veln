use super::{
    DECLARATIONS, DIVISION, Fixture, REMAINDER, Type, analyze, check_diagnostics, effects, facts,
    sorted,
};

#[test]
fn transported_selection_cannot_supply_a_different_owner_impossible_tag_or_invalid_pattern() {
    const NEGATIVE_DECLARATIONS: &str = "\
        type Other\n Box(n: Int)\nend\n\
        type Choice\n Present(n: Int)\n Empty\nend\n\
        fn absent<T>(tag: T, n: Int) -> Choice::Empty\n Empty\nend\n\
        fn absent_field<T>(tag: T, n: Int) -> {b: Choice::Empty}\n {b: Empty}\nend\n\
        fn absent_box<T>(tag: T, n: Int) -> {b: Box}\n {b: Box(n)}\nend\n\
        fn other_box<T>(tag: T, n: Int) -> Other\n Other::Box(n)\nend\n\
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
        (
            "different field labels cannot agree",
            "let selected = if flag\n {a: fixed_box(true, x / 0)}\n else\n {b: fixed_box(false, y / 0)}\n end",
            "selected.b",
            "Box::Box(n)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
        (
            "same field with different written owners",
            "let selected = if flag\n {b: fixed_box(true, x / 0)}\n else\n {b: other_box(false, y / 0)}\n end",
            "selected.b",
            "Box::Box(n)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
        (
            "an outer join does not restore a conflicting field",
            "let selected = if flag\n if flag\n {b: fixed_box(true, x / 0)}\n else\n {b: other_box(false, y / 0)}\n end\n else\n {b: fixed_box(false, x % 0)}\n end",
            "selected.b",
            "Box::Box(n)",
            &[DIVISION, DIVISION, REMAINDER][..],
            &["x / 0", "y / 0", "x % 0"][..],
        ),
        (
            "joined Ok cannot combine different written types or tags",
            "let selected = match flag\n true => Result::Ok(int_missing(true, x / 0))\n false => Result::Ok(bool_value(false, y / 0))\n end",
            "selected?",
            "Value(n)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
        (
            "joined Ok cannot make a written tag possible",
            "let selected = if flag\n Result::Ok(absent(true, x / 0))\n else\n Result::Ok(absent(false, y / 0))\n end",
            "selected?",
            "Present(n)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
        (
            "joined Ok cannot validate a wrong pattern arity",
            "let selected = if flag\n Result::Ok(fixed_box(true, x / 0))\n else\n Result::Ok(fixed_box(false, y / 0))\n end",
            "selected?",
            "Box::Box(n, _)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
        (
            "joined Err payload is not success evidence",
            "let selected = if flag\n Result::Err(fixed_box(true, x / 0))\n else\n Result::Err(fixed_box(false, y / 0))\n end",
            "selected?",
            "Box::Box(n)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
        (
            "Ok and Err payload paths differ",
            "let selected = if flag\n Result::Ok(fixed_box(true, x / 0))\n else\n Result::Err(fixed_box(false, y / 0))\n end",
            "selected?",
            "Box::Box(n)",
            &[DIVISION, DIVISION][..],
            &["x / 0", "y / 0"][..],
        ),
        (
            "joined lookalike Ok has a different owner",
            "let selected = if flag\n OtherResult::Ok(fixed_box(true, x / 0))\n else\n OtherResult::Ok(fixed_box(false, y / 0))\n end",
            "selected?",
            "Box::Box(n)",
            &[
                DIVISION,
                "type.inference_ambiguous",
                DIVISION,
                "type.inference_ambiguous",
            ][..],
            &["x / 0", "y / 0"][..],
        ),
    ] {
        eprintln!("{case}");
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
        (
            "joined record field",
            format!(
                "let saved = if flag\n {{b: fixed_box({speculative}, x / 0)}}\n else\n {{b: fixed_box(false, y / 0)}}\n end\n match saved.b\n Box(n) => begin\n relay(n)\n keep(n)\n end\n end"
            ),
            &["x / 0", "y / 0"][..],
        ),
        (
            "joined Ok success",
            format!(
                "let saved = match flag\n true => Ok(fixed_box({speculative}, x / 0))\n false => Ok(fixed_box(false, y / 0))\n end\n match saved?\n Box(n) => begin\n relay(n)\n keep(n)\n end\n end"
            ),
            &["x / 0", "y / 0"][..],
        ),
    ] {
        eprintln!("{route}");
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
        check_independent_nominal_facts(&fixture, route, &source, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn check_independent_nominal_facts(
    fixture: &Fixture,
    route: &str,
    source: &str,
    failures: &mut Vec<String>,
) {
    let relay = fixture.environment.function("relay").unwrap();
    let instances = sorted(
        facts(fixture, "probe")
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
        sorted(effects(fixture, "probe")),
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
