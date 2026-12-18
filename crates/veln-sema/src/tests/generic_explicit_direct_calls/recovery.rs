use super::*;

#[test]
fn generic_explicit_failures_do_not_contaminate_later_calls_or_local_inference() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}fn ordinary(value: Int) -> Int\n value\nend\nfn caller() -> ()\n\
        let a = identity<Int>(\"bad\")\n\
        let b: String = identity<String>(\"ok\")\n\
        let c = identity<Int, String>(1)\n\
        let d = ordinary<Int>(1)\n\
        let e = identity<Missing>(1)\n\
        let f: String = identity<Int>(1)\n\
        let local = []\n\
        let fixed: Vec<Int> = local\n\
        ()\nend\n"
    ));
    for (id, line) in [
        ("type.mismatch", 8),
        ("type.type_argument_count", 10),
        ("type.type_argument_count", 11),
        ("name.unresolved", 12),
        ("type.mismatch", 13),
    ] {
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic.id == id
                && diagnostic.span.as_ref().unwrap().start.line == line),
            "{diagnostics:#?}"
        );
    }
    assert!(
        !diagnostics
            .iter()
            .any(|diagnostic| [9, 14, 15].contains(&diagnostic.span.as_ref().unwrap().start.line)),
        "{diagnostics:#?}"
    );
    let environment = TypeEnvironment::from_module(&module);
    assert_eq!(
        environment.function("ordinary").unwrap().params,
        [Type::int()]
    );
    let signature = environment.function("identity").unwrap();
    assert!(
        matches!(&signature.params[0], Type::Named { identity, .. } if identity.as_ref() == signature.type_parameters[0].identity)
    );
}

#[test]
fn generic_explicit_rejected_calls_restore_shared_pending_locals() {
    for (rejected, annotation) in [
        ("first<Vec<Int>>(xs, [\"bad\"])", ""),
        ("identity<Vec<Int>>(first<Vec<Int>>(xs, [\"bad\"]))", ""),
        ("identity<Vec<Int>>(xs)", ": String"),
    ] {
        let (_, diagnostics) = analyze(&format!(
            "{IDENTITY}fn first<T>(first: T, second: T) -> T\n first\nend\n\
            fn caller() -> ()\n\
             let xs = []\n\
             let alias = xs\n\
             let bad{annotation} = {rejected}\n\
             let good = first<Vec<String>>(alias, [\"good\"])\n\
             let fixed: Vec<String> = xs\n\
             let probe: Vec<Int> = xs\n\
             ()\nend\n"
        ));
        let mismatches = diagnostics
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.id.as_str(),
                    diagnostic.span.as_ref().unwrap().start.line,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            mismatches,
            [("type.mismatch", 10), ("type.mismatch", 13)],
            "{diagnostics:#?}"
        );
        assert_eq!(
            diagnostics[1].message,
            "expected `Vec<Int>`, but found `Vec<String>`"
        );
    }
}

#[test]
fn generic_explicit_wrong_value_arity_does_not_complete_a_shared_local() {
    let (module, diagnostics) = analyze(concat!(
        "fn first<T>(first: T, second: T) -> T\n first\nend\n",
        "fn caller() -> ()\n",
        " let xs = []\n",
        " let bad = first<Vec<Int>>(xs)\n",
        " let good = first<Vec<String>>(xs, [\"good\"])\n",
        " ()\nend\n",
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "core.call_arity_mismatch");
    assert_eq!(diagnostics[0].span.as_ref().unwrap().start.line, 6);
    // Semantic admission rejects arity before publishing a checked instance.
    let lowered = lower_checked_surface_module(&module);
    assert_eq!(lowered.diagnostics.len(), 1, "{:#?}", lowered.diagnostics);
    assert_eq!(lowered.diagnostics[0].id, "core.call_arity_mismatch");
    assert_eq!(lowered.diagnostics[0].span.as_ref().unwrap().start.line, 6);
}

#[test]
fn generic_explicit_recovery_keeps_independent_argument_diagnostics() {
    let (_, diagnostics) = analyze(concat!(
        "fn first<T>(first: T, second: T, third: T) -> T\n first\nend\n",
        "fn caller() -> ()\n",
        " let xs = []\n",
        " let bad = first<Vec<Int>>(xs, [\"bad\"], [true])\n",
        " let good = first<Vec<String>>(xs, [\"good\"], [])\n",
        " ()\nend\n",
    ));
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.id == "type.mismatch"
                && diagnostic.span.as_ref().unwrap().start.line == 6),
        "{diagnostics:#?}"
    );
}

#[test]
fn generic_explicit_unresolved_unused_arguments_do_not_complete_pending_locals() {
    for (initializer, outer, local) in [
        ("[]", "Vec", "xs"),
        ("[]", "Vec", "alias"),
        ("Some([])", "Option<Vec", "alias"),
    ] {
        let (int_type, string_type) = if outer == "Vec" {
            ("Vec<Int>", "Vec<String>")
        } else {
            ("Option<Vec<Int>>", "Option<Vec<String>>")
        };
        let alias = if local == "alias" {
            " let alias = xs\n"
        } else {
            ""
        };
        let (_, diagnostics) = analyze(&format!(
            "fn first<A, B>(first: A) -> A\n first\nend\nfn caller() -> ()\n let xs = {initializer}\n{alias} let bad = first<{int_type}, Missing>(xs)\n let good = first<{string_type}, Int>({local})\n let probe: {int_type} = xs\n let fixed: {string_type} = {local}\n ()\nend\n"
        ));
        let bad_line = if alias.is_empty() { 6 } else { 7 };
        assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "name.unresolved"
                    && d.span.as_ref().unwrap().start.line == bad_line),
            "{diagnostics:#?}"
        );
        let mismatch = diagnostics
            .iter()
            .find(|d| d.id == "type.mismatch")
            .unwrap_or_else(|| panic!("{diagnostics:#?}"));
        assert_eq!(mismatch.span.as_ref().unwrap().start.line, bad_line + 2);
        assert!(mismatch.message.contains("String"), "{mismatch:#?}");
    }
}

#[test]
fn generic_explicit_argument_local_aliases_preserve_shared_facts_across_transactions() {
    for (argument, second, failure_fragment) in [
        ("let alias = xs\n alias", "[\"bad\"]", "[\"bad\"]"),
        (
            "let alias = xs\n identity<Vec<Int>>(alias)",
            "[\"bad\"]",
            "[\"bad\"]",
        ),
        (
            "let alias = xs\n let rejected = first<Vec<Int>>(alias, [\"inner bad\"])\n alias",
            "[1]",
            "[\"inner bad\"]",
        ),
    ] {
        let text = format!(
            "{IDENTITY}fn first<T>(first: T, second: T) -> T\n first\nend\n\
             fn caller() -> ()\n let xs = []\n let bad = first<Vec<Int>>(begin\n {argument}\n end, {second})\n\
             let good = first<Vec<String>>(xs, [\"good\"])\n let fixed: Vec<String> = xs\n\
             let probe: Vec<Int> = xs\n ()\nend\n"
        );
        let (_, diagnostics) = analyze(&text);
        let line_of = |fragment| {
            text.lines()
                .position(|line| line.contains(fragment))
                .unwrap()
                + 1
        };
        assert_eq!(diagnostics.len(), 2, "{text}\n{diagnostics:#?}");
        for (diagnostic, line) in diagnostics
            .iter()
            .zip([line_of(failure_fragment), line_of("let probe")])
        {
            assert_eq!(diagnostic.id, "type.mismatch", "{diagnostic:#?}");
            assert_eq!(
                diagnostic.span.as_ref().unwrap().start.line,
                line,
                "{text}\n{diagnostics:#?}"
            );
        }
        assert_eq!(
            diagnostics[1].message,
            "expected `Vec<Int>`, but found `Vec<String>`"
        );
    }
}

#[test]
fn generic_explicit_success_commits_argument_local_alias_completion_without_reviving_scopes() {
    let (_, diagnostics) = analyze(&format!(
        "{IDENTITY}fn first<T>(first: T, second: T) -> T\n first\nend\n\
         fn caller() -> ()\n let xs = []\n let good = first<Vec<Int>>(begin\n\
         let alias = xs\n identity<Vec<Int>>(alias)\n end, [1])\n\
         let fixed: Vec<Int> = xs\n let probe: Vec<String> = xs\n ()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        "expected `Vec<String>`, but found `Vec<Int>`"
    );

    let (_, diagnostics) = analyze(&format!(
        "{IDENTITY}fn first<T>(first: T, second: T) -> T\n first\nend\n\
         fn caller() -> ()\n let xs = []\n let bad = first<Vec<Int>>(begin\n\
         let temporary = []\n let completed = identity<Vec<Int>>(temporary)\n\
         let alias = xs\n identity<Vec<Int>>(alias)\n end, begin\n\
         let temporary = []\n let completed = identity<Vec<String>>(temporary)\n completed\n end)\n\
         let temporary = []\n let temporary_fixed: Vec<Bool> = temporary\n\
         let good = first<Vec<String>>(xs, [\"good\"])\n let fixed: Vec<String> = xs\n ()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
}

#[test]
fn explicit_call_awaits_a_recursive_argument_without_lending_its_result() {
    let mut mismatches = Vec::new();
    for (case, declarations, body, result, diagnostic) in [
        (
            "independent scalar result",
            "",
            "fn f()\n true or identity<Bool>(f())\nend\n",
            Type::bool(),
            None,
        ),
        (
            "recursive argument below a prefix",
            "",
            "fn f()\n true or identity<Bool>(not f())\nend\n",
            Type::bool(),
            None,
        ),
        (
            "recursive argument below equality",
            "",
            "fn f()\n true or identity<Bool>(f() == false)\nend\n",
            Type::bool(),
            None,
        ),
        (
            "recursive argument below a Boolean binary operator",
            "",
            "fn f()\n true or identity<Bool>(f() and false)\nend\n",
            Type::bool(),
            None,
        ),
        (
            "recursive argument in an if guard",
            "",
            "fn f()\n true or identity<Bool>(if f()\n false\n else\n true\n end)\nend\n",
            Type::bool(),
            None,
        ),
        (
            "recursive argument to a fixed call",
            "fn fixed(x: Bool) -> Bool\n x\nend\n",
            "fn f()\n true or identity<Bool>(fixed(f()))\nend\n",
            Type::bool(),
            None,
        ),
        (
            "recursive argument in a match scrutinee",
            "",
            "fn f()\n true or identity<Bool>(match f()\n true => false\n false => true\n end)\nend\n",
            Type::bool(),
            None,
        ),
        (
            "recursive argument transported by a block local",
            "",
            "fn f()\n true or identity<Bool>(begin\n let pending = f()\n pending\n end)\nend\n",
            Type::bool(),
            None,
        ),
        (
            "recursive argument to an inferred call",
            "",
            "fn f()\n true or identity<Bool>(identity(f()))\nend\n",
            Type::bool(),
            None,
        ),
        (
            "inferred call cannot seed a wrapped explicit argument",
            "",
            "fn f()\n identity<Bool>(identity(f()))\nend\n",
            Type::Unknown,
            None,
        ),
        (
            "block comparison fails after the return seed",
            "",
            "fn f()\n true or identity<Bool>(begin\n let pending = f()\n pending == 1\n end)\nend\n",
            Type::bool(),
            Some("type.mismatch"),
        ),
        (
            "refusal is not a deferred block argument",
            "",
            "fn f(x: Int)\n true or identity<Bool>(begin\n x / 0\n let pending = f(x)\n pending\n end)\nend\n",
            Type::Unknown,
            Some("type.division_by_zero"),
        ),
        (
            "fixed call cannot seed a wrapped explicit argument",
            "fn fixed(x: Bool) -> Bool\n x\nend\n",
            "fn f()\n identity<Bool>(fixed(f()))\nend\n",
            Type::Unknown,
            None,
        ),
        (
            "wrapped equality operands resolve incompatibly",
            "",
            "fn f()\n true or identity<Bool>(f() == 1)\nend\n",
            Type::bool(),
            Some("type.mismatch"),
        ),
        (
            "recursive argument below bitwise negation",
            "",
            "fn f()\n 1 + identity<Int>(~f())\nend\n",
            Type::int(),
            None,
        ),
        (
            "recursive argument below Float negation",
            "",
            "fn f()\n 1.0 + identity<Float>(-f())\nend\n",
            Type::float(),
            None,
        ),
        (
            "incompatible prefix shape while the operand is pending",
            "fn predicate<T>(value: T) -> Bool\n true\nend\n",
            "fn f()\n true or predicate<Int>(not f())\nend\n",
            Type::Unknown,
            Some("type.mismatch"),
        ),
        (
            "seedless result",
            "",
            "fn f()\n identity<Bool>(f())\nend\n",
            Type::Unknown,
            None,
        ),
        (
            "known incompatible input",
            "",
            "fn f()\n true or identity<Bool>(1)\nend\n",
            Type::Unknown,
            Some("type.mismatch"),
        ),
        (
            "known incompatible sibling of a pending input",
            "fn first<T>(a: T, b: T) -> T\n a\nend\n",
            "fn f()\n true or first<Bool>(f(), 1)\nend\n",
            Type::Unknown,
            Some("type.mismatch"),
        ),
        (
            "argument resolves to an incompatible type",
            "fn first<T>(a: T, b: T) -> T\n a\nend\n",
            "fn f()\n true or first<Bool>(g(), f())\nend\nfn g()\n 1\nend\n",
            Type::bool(),
            Some("type.mismatch"),
        ),
        (
            "incompatible written result while the input is pending",
            "",
            "fn f()\n true or identity<Int>(f())\nend\n",
            Type::Unknown,
            Some("type.mismatch"),
        ),
        (
            "refused divisor in a comparison",
            "",
            "fn f(x: Int)\n true or identity<Bool>(x / 0 == 1)\nend\n",
            Type::Unknown,
            Some("type.division_by_zero"),
        ),
    ] {
        eprintln!("{case}");
        check_recursive_explicit_call(
            case,
            declarations,
            body,
            &result,
            diagnostic,
            &mut mismatches,
        );
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn check_recursive_explicit_call(
    case: &str,
    declarations: &str,
    body: &str,
    result: &Type,
    diagnostic: Option<&str>,
    mismatches: &mut Vec<String>,
) {
    use crate::tests::analysis_fixture::analyze;

    let source = format!("{IDENTITY}{declarations}{body}");
    let (fixture, diagnostics) = analyze(&source);
    // A nested inferred identity call is a second generic call site.
    let call_count = if body.contains("identity(f())") { 2 } else { 1 };
    if let Some(mismatch) = recursive_result_publication_mismatch(
        &fixture,
        &diagnostics,
        result,
        diagnostic,
        call_count,
    ) {
        mismatches.push(format!("{case}\n{source}\n{mismatch}"));
    }
    #[cfg(feature = "typing-oracle")]
    if let Some(mismatch) = recursive_call_admission_mismatch(
        &fixture,
        admitted_recursive_call_expected(result, diagnostic),
        call_count,
    ) {
        mismatches.push(format!("{case}\n{source}\n{mismatch}"));
    }
}

fn recursive_result_publication_mismatch(
    fixture: &crate::tests::analysis_fixture::Fixture,
    diagnostics: &[veln_diagnostics::Diagnostic],
    result: &Type,
    diagnostic: Option<&str>,
    call_count: usize,
) -> Option<String> {
    use crate::tests::analysis_fixture::facts;

    let function = fixture.environment.function("f").unwrap();
    let accepted = admitted_recursive_call_expected(result, diagnostic);
    let ids = diagnostics
        .iter()
        .map(|d| d.id.as_str())
        .collect::<Vec<_>>();
    let instances = facts(fixture, "f")
        .generic
        .values()
        .map(|instance| {
            (
                instance.ordinary_arguments.as_slice(),
                instance.result.as_type(),
            )
        })
        .collect::<Vec<_>>();
    // An unresolved argument is not a new source diagnostic, nor may its
    // recovery shape produce a committed explicit instance.
    let valid = function.return_type == *result
        && ids.iter().copied().eq(diagnostic)
        && if accepted {
            instances.len() == call_count
                && instances
                    .iter()
                    .all(|instance| *instance == (std::slice::from_ref(result), result))
        } else {
            instances.is_empty()
        };
    (!valid).then(|| format!("expected {result:?}, {diagnostic:?}, accepted {accepted}\nobserved {:?}, {ids:?}, {instances:?}", function.return_type))
}

fn admitted_recursive_call_expected(result: &Type, diagnostic: Option<&str>) -> bool {
    // These bodies contain only the construct under test. A concrete recovery
    // result can be published without admitting a diagnosed invocation.
    *result != Type::Unknown && diagnostic.is_none()
}

#[cfg(feature = "typing-oracle")]
fn recursive_call_admission_mismatch(
    fixture: &crate::tests::analysis_fixture::Fixture,
    accepted: bool,
    call_count: usize,
) -> Option<String> {
    use crate::typing_oracle::observations::{Evidence, observe};

    let f_index = fixture
        .functions
        .iter()
        .position(|f| f.name.as_deref() == Some("f"))
        .unwrap();
    let observations = observe(fixture);
    let body = &fixture.functions[f_index].body;
    let [
        veln_ast::BodyLine {
            kind: veln_ast::BodyLineKind::Expr { expr },
            ..
        },
    ] = body.as_slice()
    else {
        panic!("expected one tail expression: {body:#?}");
    };
    let mut sites = Vec::new();
    generic_call_sites(expr, &mut sites);
    let observed = sites
        .iter()
        .map(|(span, id, callee)| {
            (
                *span,
                observations[f_index].decisions.get(id),
                observations[f_index].instances.contains_key(callee),
            )
        })
        .collect::<Vec<_>>();
    let valid = observed.len() == call_count
        && observed.iter().all(|(_, decision, instance)| {
            *instance == accepted
                && decision.is_some_and(|decision| {
                    decision.admitted == accepted
                        && (!accepted
                            || decision
                                .arguments
                                .iter()
                                .all(|(_, e)| *e == Evidence::Accepted))
                })
        });
    (!valid).then(|| format!("expected {call_count} call sites with admission and instance {accepted}\nobserved {observed:#?}"))
}

#[cfg(feature = "typing-oracle")]
fn generic_call_sites(
    expr: &veln_ast::Expr,
    sites: &mut Vec<(usize, veln_ast::NodeId, veln_ast::NodeId)>,
) {
    if let veln_ast::ExprKind::Call { callee, .. } = &expr.kind
        && callee.callee_name_path().is_some_and(|path| {
            matches!(path, [name] if matches!(name.as_str(), "identity" | "first" | "predicate" | "apply"))
        })
    {
        sites.push((expr.span.start.offset, expr.node_id, callee.node_id));
    }
    expr.for_each_child(&mut |child| generic_call_sites(child, sites));
}

#[test]
fn row_explicit_call_awaits_and_rechecks_recursive_arguments() {
    use crate::tests::analysis_fixture::analyze;

    const APPLY: &str = "fn apply<T, effect E>(f: fn(T) -> T effects [...E], x: T) -> T effects [...E]\n f(x)\nend\n";
    let mut mismatches = Vec::new();
    for (case, declaration, body, result, diagnostic, effects) in [
        (
            "independent scalar seed with a pure callback",
            "fn same(x: Bool) -> Bool\n x\nend\n",
            "fn f()\n true or apply<Bool>(same, f())\nend\n",
            Type::bool(),
            None,
            &[][..],
        ),
        (
            "independent scalar seed with an effectful callback",
            "fn same(x: Bool) -> Bool effects [stdio]\n x\nend\n",
            "fn f()\n true or apply<Bool>(same, not f())\nend\n",
            Type::bool(),
            None,
            &["stdio"][..],
        ),
        (
            "effect row waits through a fixed call and conditional argument",
            "fn same(x: Bool) -> Bool effects [stdio]\n x\nend\n",
            "fn f()\n true or apply<Bool>(same, same(if f()\n false\n else\n true\n end))\nend\n",
            Type::bool(),
            None,
            &["stdio"][..],
        ),
        (
            "written result is not a seed",
            "fn same(x: Bool) -> Bool effects [stdio]\n x\nend\n",
            "fn f()\n apply<Bool>(same, f())\nend\n",
            Type::Unknown,
            Some("type.private_inference_incomplete"),
            &[][..],
        ),
        (
            "seedless prefixed argument",
            "fn same(x: Bool) -> Bool effects [stdio]\n x\nend\n",
            "fn f()\n apply<Bool>(same, not f())\nend\n",
            Type::Unknown,
            Some("type.private_inference_incomplete"),
            &[][..],
        ),
        (
            "known incompatible callback with a pending argument",
            "fn same(x: Int) -> Int effects [stdio]\n x\nend\n",
            "fn f()\n true or apply<Bool>(same, f())\nend\n",
            Type::Unknown,
            Some("type.mismatch"),
            &[][..],
        ),
        (
            "pending argument resolves incompatibly",
            "fn same(x: Bool) -> Bool effects [stdio]\n x\nend\n",
            "fn f()\n true or apply<Bool>(same, g())\nend\nfn g()\n f()\n 1\nend\n",
            Type::bool(),
            Some("type.mismatch"),
            &[][..],
        ),
        (
            "divisor refusal retains argument evaluation but not invocation effects",
            "fn same(x: Bool) -> Bool effects [stdio]\n x\nend\nfn measured(x: Int) -> Int effects [fs]\n x\nend\n",
            "fn f(x: Int)\n true or apply<Bool>(same, not (measured(x) / 0 == 1))\nend\n",
            Type::Unknown,
            Some("type.division_by_zero"),
            &["fs"][..],
        ),
    ] {
        eprintln!("{case}");
        let source = format!("{APPLY}{declaration}{body}");
        let (fixture, diagnostics) = analyze(&source);
        let accepted = admitted_recursive_call_expected(&result, diagnostic);
        if let Some(mismatch) =
            recursive_result_publication_mismatch(&fixture, &diagnostics, &result, diagnostic, 1)
        {
            mismatches.push(format!("{case}\n{source}\n{mismatch}"));
        }
        if let Some(mismatch) = row_effect_publication_mismatch(&fixture, accepted, effects) {
            mismatches.push(format!("{case}\n{source}\n{mismatch}"));
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(mismatch) = recursive_call_admission_mismatch(&fixture, accepted, 1) {
            mismatches.push(format!("{case}\n{source}\n{mismatch}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn row_effect_publication_mismatch(
    fixture: &crate::tests::analysis_fixture::Fixture,
    accepted: bool,
    effects: &[&str],
) -> Option<String> {
    use crate::tests::analysis_fixture::facts;

    let function = fixture.environment.function("f").unwrap();
    let callback_rows = facts(fixture, "f")
        .generic
        .values()
        .filter_map(|instance| match &instance.params[0] {
            Type::Function { effects, .. } => Some(effects.as_slice()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let expected_rows = if accepted { vec![effects] } else { vec![] };
    (function.effects != effects || callback_rows != expected_rows).then(|| {
        format!(
            "expected effects {effects:?}, callback rows {expected_rows:?}\nobserved {:?}, {callback_rows:?}",
            function.effects,
        )
    })
}
