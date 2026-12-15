use super::*;

fn check(input: &str) -> Vec<Diagnostic> {
    let parsed = parse(&SourceFile::new("main.veln", input));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    lower_checked_surface_module(&lower_surface_ast(&parsed.tree)).diagnostics
}

#[test]
fn equality_uses_a_common_shape_and_completes_nullary_payloads() {
    let diagnostics = check(concat!(
        "type State\n  Ready\n  Closed\nend\n",
        "type Box<T>\n  Box(T)\nend\n",
        "fn compare(state: State, opt: Option<Int>, narrow: Box<State::Ready>, wide: Box<State>)\n",
        "  state == Ready and Ready == state and Ready != Closed ",
        "and opt == None and None == opt and Some(1) == None ",
        "and narrow == wide\nend\n",
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn equality_rejects_incompatible_values_and_functions_at_the_operand() {
    assert_source_cases(
        &[
            (
                "scalar shapes",
                "fn f() -> Bool\n  1 == \"a\"\nend\n",
                ("type.mismatch", 2, 8, 11),
            ),
            (
                "variant and scalar",
                "fn f() -> Bool\n  Some(1) == \"x\"\nend\n",
                ("type.mismatch", 2, 14, 17),
            ),
            (
                "nominal and scalar",
                "fn f(x: Option<Int>) -> Bool\n  x == 3\nend\n",
                ("type.mismatch", 2, 8, 9),
            ),
            (
                "numeric types",
                "fn f() -> Bool\n  1 != 1.0\nend\n",
                ("type.mismatch", 2, 8, 11),
            ),
            (
                "local function value",
                "fn f(cb: fn(Int) -> Int) -> Bool\n  cb == 0\nend\n",
                ("type.equality_function_operand", 2, 3, 5),
            ),
            (
                "function reference",
                "fn cb(x: Int) -> Int\n  x\nend\nfn f() -> Bool\n  0 == cb\nend\n",
                ("type.equality_function_operand", 5, 8, 10),
            ),
            (
                "function field",
                "fn f(r: { cb: fn(Int) -> Int }) -> Bool\n  r.cb == 0\nend\n",
                ("type.equality_function_operand", 2, 3, 7),
            ),
        ],
        |input, (id, line, start, end)| {
            let diagnostics = check(input);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
            let diagnostic = &diagnostics[0];
            assert_eq!(diagnostic.id, id);
            assert_diagnostic_span(diagnostic, line, start, line, end);
        },
    );
}

#[test]
fn nominal_equality_distinguishes_declaration_owners() {
    let parts = [
        ("a", "pub type State\n  pub Ready\nend\n"),
        ("b", "pub type State\n  pub Ready\nend\n"),
        (
            "main",
            "use a\nuse b\nfn compare(x: a::State, y: b::State) -> Bool\n  x == y\nend\n",
        ),
    ];
    let module = merged_modules_with_identities(
        parts
            .into_iter()
            .map(|(name, source)| (name, SourceFile::new(format!("{name}.veln"), source)))
            .collect(),
    );
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
    assert_diagnostic_span(&diagnostics[0], 4, 8, 4, 9);
}
