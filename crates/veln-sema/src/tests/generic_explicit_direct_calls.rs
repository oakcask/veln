use super::*;
use crate::semantic_model::Type;
use crate::types::TypeEnvironment;

fn analyze(text: &str) -> (SurfaceModule, Vec<Diagnostic>) {
    let source = SourceFile::new("main.veln", text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    (module, diagnostics)
}

const IDENTITY: &str = "fn identity<T>(value: T) -> T\n value\nend\n";

#[test]
fn generic_explicit_calls_are_independent_in_both_orders_and_keep_rigid_signature() {
    for calls in [
        " let number: Int = identity<Int>(42)\n let text: String = identity<String>(\"hello\")\n",
        " let text: String = identity<String>(\"hello\")\n let number: Int = identity<Int>(42)\n",
    ] {
        let text = format!(
            "{IDENTITY}fn caller() -> {{number: Int, text: String}}\n{calls} {{number: number, text: text}}\nend\n"
        );
        let (module, diagnostics) = analyze(&text);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let environment = TypeEnvironment::from_module(&module);
        let signature = environment.function("identity").unwrap();
        assert_eq!(signature.params[0], signature.return_type);
        assert!(
            matches!(&signature.return_type, Type::Named { identity, .. } if identity.as_ref() == signature.type_parameters[0].identity)
        );
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        assert_eq!(
            core.functions
                .iter()
                .filter(|function| function.name == "identity")
                .count(),
            1
        );
        let caller = core
            .functions
            .iter()
            .find(|function| function.name == "caller")
            .unwrap();
        let mut types = Vec::new();
        for statement in caller.body.iter().take(2) {
            let CoreStmtKind::Let { expr, .. } = &statement.kind else {
                panic!("{statement:?}");
            };
            assert!(
                matches!(&expr.kind, CoreExprKind::Call { target: CoreCallTarget::Function(name), args } if name == "identity" && args.len() == 1)
            );
            types.push(expr.ty.clone());
        }
        if calls.starts_with(" let number") {
            assert_eq!(types, [CoreType::int(), CoreType::string()]);
        } else {
            assert_eq!(types, [CoreType::string(), CoreType::int()]);
        }
    }
}

#[test]
fn generic_explicit_substitution_reaches_all_type_structures_and_declaration_order() {
    let (_, diagnostics) = analyze(concat!(
        "type Boxed<T>\n Boxed(value: T)\nend\n",
        "fn second<A, B>(first: A, second: B) -> B\n second\nend\n",
        "fn empty<T>() -> Vec<T>\n []\nend\n",
        "fn record<T>(value: {item: T}) -> {item: T}\n value\nend\n",
        "fn nested<T>(value: Boxed<Option<Vec<T>>>) -> Boxed<Option<Vec<T>>>\n value\nend\n",
        "fn callback<T>(value: fn(T) -> T) -> fn(T) -> T\n value\nend\n",
        "fn refined<T>(value: Option<T>::Some) -> Option<T>::Some\n value\nend\n",
        "fn increment(value: Int) -> Int\n value + 1\nend\n",
        "fn caller() -> ()\n",
        " let a: String = second<Int, String>(42, \"ok\")\n",
        " let b: Vec<Int> = empty<Int>()\n",
        " let c: {item: String} = record<String>({item: a})\n",
        " let d: Boxed<Option<Vec<Int>>> = nested<Int>(Boxed(Some([42])))\n",
        " let e: fn(Int) -> Int = callback<Int>(increment)\n",
        " let f: Option<Int>::Some = refined<Int>(Some(42))\n",
        " ()\nend\n",
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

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
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    // Value arity is diagnosed by checked lowering, after semantic recovery.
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
fn generic_explicit_recursive_groups_include_executable_contract_calls() {
    for contract in ["require bounce()", "ensure bounce()"] {
        for (bounce, expected_failures) in [("left<Int>(1)", 2), ("true", 0)] {
            let (_, diagnostics) = analyze(&format!(
                "fn left<T>(value: T) -> Bool\n right<Vec<T>>([value])\nend\n\
                fn right<U>(value: U) -> Bool\n {contract}\n let bounce = 1\n true\nend\n\
                fn bounce() -> Bool\n {bounce}\nend\n\
                pub fn main() -> Bool\n left<String>(\"start\")\nend\n"
            ));
            assert_eq!(diagnostics.len(), expected_failures, "{diagnostics:#?}");
            assert!(
                diagnostics
                    .iter()
                    .all(|diagnostic| diagnostic.id == "type.polymorphic_recursion"),
                "{diagnostics:#?}"
            );
        }
    }
}

#[test]
fn generic_explicit_results_select_float_operators_without_expected_types() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}fn ordinary() -> Float\n 1.5\nend\n\
        fn caller() -> Float\n\
         let both = identity<Float>(1.5) + identity<Float>(2.5)\n\
         let left = identity<Float>(1.5) + ordinary()\n\
         let right = ordinary() + identity<Float>(2.5)\n\
         let control = ordinary() + ordinary()\n\
         both + left + right + control\nend\n"
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let caller = core
        .functions
        .iter()
        .find(|function| function.name == "caller")
        .unwrap();
    for statement in caller.body.iter().take(4) {
        let CoreStmtKind::Let { expr, .. } = &statement.kind else {
            panic!("{statement:?}");
        };
        assert_eq!(expr.ty, CoreType::float());
    }
}

#[test]
fn generic_explicit_helpers_accept_caller_rigid_types_but_cycles_cannot_change_them() {
    let (_, diagnostics) = analyze(&format!(
        "{IDENTITY}\
        fn helper<T>(value: T) -> T\n identity<T>(value)\nend\n\
        fn same<T>(value: T) -> T\n same<T>(value)\nend\n\
        fn growing<T>(value: T) -> ()\n growing<Vec<T>>([value])\nend\n\
        fn left<T>(value: T) -> ()\n right<Vec<T>>([value])\nend\n\
        fn right<U>(value: U) -> ()\n left<U>(value)\nend\n"
    ));
    let failures = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.id == "type.polymorphic_recursion")
        .collect::<Vec<_>>();
    assert_eq!(failures.len(), 2, "{diagnostics:#?}");
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(failures.iter().all(|failure| !failure.related.is_empty()));
}

#[test]
fn generic_explicit_calls_do_not_specialize_an_invalid_definition() {
    let (_, diagnostics) = analyze(
        "fn invalid<T>(value: T) -> T\n value + 1\nend\nfn caller() -> Int\n invalid<Int>(1)\nend\n",
    );
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic
            .span
            .as_ref()
            .is_some_and(|span| span.start.line == 2)),
        "{diagnostics:#?}"
    );
}

#[test]
fn generic_explicit_type_arguments_keep_import_visibility_and_nominal_identity() {
    let module = merged_modules_with_identities(vec![
        (
            "left",
            SourceFile::new(
                "left.veln",
                "pub type Item\n pub Left\nend\ntype Private\n Private\nend\n",
            ),
        ),
        (
            "right",
            SourceFile::new("right.veln", "pub type Item\n pub Right\nend\n"),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                format!(
                    "use left\nuse right\n{IDENTITY}fn caller(value: right::Item) -> ()\n let valid: right::Item = identity<right::Item>(value)\n let wrong = identity<left::Item>(value)\n let hidden = identity<left::Private>(value)\n let missing = identity<absent::Item>(value)\n ()\nend\n"
                ),
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "type.mismatch"
                && diagnostic.span.as_ref().unwrap().start.line == 8),
        "{diagnostics:#?}"
    );
    for name in ["Private", "absent"] {
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "name.unresolved"
                    && diagnostic.message.contains(name)),
            "{diagnostics:#?}"
        );
    }
    assert!(
        !diagnostics.iter().any(
            |diagnostic| diagnostic
                .span
                .as_ref()
                .is_some_and(|span| span.file.as_str() == "app.veln" && span.start.line == 7)
        ),
        "{diagnostics:#?}"
    );
}

#[test]
fn generic_explicit_recursive_groups_support_same_type_mutual_calls_and_acyclic_composites() {
    let (_, diagnostics) = analyze(concat!(
        "fn helper<T>(value: T) -> T\n value\nend\n",
        "fn wrap<T>(value: T) -> Vec<T>\n helper<Vec<T>>([value])\nend\n",
        "fn left<T>(value: T) -> T\n right<T>(value)\nend\n",
        "fn right<U>(value: U) -> U\n left<U>(value)\nend\n",
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn generic_explicit_calls_do_not_enable_aliases_imports_or_joint_effect_binders() {
    let module = merged_modules_with_identities(vec![
        (
            "api",
            SourceFile::new(
                "api.veln",
                "pub fn imported<T>(value: T) -> T\n value\nend\n",
            ),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                format!(
                    "use api\n{IDENTITY}pub fn renamed = identity\nfn joint<T, effect E>(value: T) -> T\n value\nend\nfn caller() -> ()\n let a = renamed<Int>(1)\n let b = api::imported<Int>(1)\n let c = joint<Int>(1)\n ()\nend\n"
                ),
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(
        diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.id == "type.explicit_type_arguments")
            .count(),
        3,
        "{diagnostics:#?}"
    );
}

#[test]
fn generic_explicit_scoped_value_names_do_not_create_false_recursive_edges() {
    let (_, diagnostics) = analyze(concat!(
        "fn start<T>(value: T) -> T\n finish<T>(value)\nend\n",
        "fn finish<U>(value: U) -> U\n let start: Int = 1\n let observed = start\n helper<Vec<U>>([value])\n value\nend\n",
        "fn helper<V>(value: V) -> V\n value\nend\n",
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn generic_explicit_large_recursive_groups_and_neighboring_modules_terminate() {
    use std::time::Instant;
    for size in [128, 256] {
        let mut text = IDENTITY.to_string();
        for index in 0..size {
            let next = (index + 1) % size;
            text.push_str(&format!("fn ring_{index}<T>(value: T) -> ()\n"));
            if index == 0 {
                text.push_str(&format!(" ring_{next}<Vec<T>>([value])\nend\n"));
            } else {
                text.push_str(&format!(" ring_{next}<T>(value)\nend\n"));
            }
            text.push_str(&format!(
                "fn helper_{index}<T>(value: T) -> T\n identity<T>(value)\nend\n"
            ));
        }
        let source = SourceFile::new("main.veln", text);
        let started = Instant::now();
        let parsed = parse(&source);
        let module = lower_surface_ast(&parsed.tree);
        let parse_time = started.elapsed();
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let started = Instant::now();
        let diagnostics = analyze_surface_module(&module);
        eprintln!(
            "generic explicit group size={size}: parse/lower={parse_time:?}, analysis={:?}",
            started.elapsed()
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.polymorphic_recursion");
    }
}
