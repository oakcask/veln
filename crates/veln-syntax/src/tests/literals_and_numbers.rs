use super::*;

#[test]
fn non_finite_spellings_remain_identifiers() {
    let source = SourceFile::new("main.veln", "nan inf infinity");

    let tokens = lex(&source)
        .tokens
        .into_iter()
        .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Eof))
        .map(|token| (token.kind, token.text))
        .collect::<Vec<_>>();

    assert_eq!(
        tokens,
        vec![
            (TokenKind::Ident, "nan".to_string()),
            (TokenKind::Ident, "inf".to_string()),
            (TokenKind::Ident, "infinity".to_string()),
        ]
    );
}

#[test]
fn lexes_binary_and_hexadecimal_integer_candidates_as_complete_tokens() {
    let source = SourceFile::new(
        "main.veln",
        "0b00101 0x00Cafe 0b102 0B1P0 0b1p0 0Xff 0x1.2 0b10_01 0x",
    );

    let tokens = lex(&source)
        .tokens
        .into_iter()
        .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Eof))
        .map(|token| (token.kind, token.text))
        .collect::<Vec<_>>();

    assert_eq!(
        tokens,
        vec![
            (TokenKind::Int, "0b00101".to_string()),
            (TokenKind::Int, "0x00Cafe".to_string()),
            (TokenKind::MalformedInt, "0b102".to_string()),
            (TokenKind::MalformedInt, "0B1P0".to_string()),
            (TokenKind::MalformedInt, "0b1p0".to_string()),
            (TokenKind::MalformedInt, "0Xff".to_string()),
            (TokenKind::Float, "0x1.2".to_string()),
            (TokenKind::MalformedInt, "0b10_01".to_string()),
            (TokenKind::MalformedInt, "0x".to_string()),
        ]
    );
}

#[test]
fn number_tokens_preserve_fraction_and_member_access_boundaries() {
    let source = SourceFile::new("numbers.veln", "42.5 42.member 0b10.1 0b10.member 0xCafe+1");

    let tokens = lex(&source)
        .tokens
        .into_iter()
        .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Eof))
        .map(|token| (token.kind, token.text))
        .collect::<Vec<_>>();

    assert_eq!(
        tokens,
        vec![
            (TokenKind::Float, "42.5".to_string()),
            (TokenKind::Int, "42".to_string()),
            (TokenKind::Dot, ".".to_string()),
            (TokenKind::Ident, "member".to_string()),
            (TokenKind::MalformedInt, "0b10.1".to_string()),
            (TokenKind::Int, "0b10".to_string()),
            (TokenKind::Dot, ".".to_string()),
            (TokenKind::Ident, "member".to_string()),
            (TokenKind::Int, "0xCafe".to_string()),
            (TokenKind::Plus, "+".to_string()),
            (TokenKind::Int, "1".to_string()),
        ]
    );
}

#[test]
fn lexes_compound_operators_with_longest_matching_tokens() {
    let source = SourceFile::new(
        "operators.veln",
        "-> => :: == != <= << >= >>> >> > |> | & ^ ~",
    );

    let tokens = lex(&source)
        .tokens
        .into_iter()
        .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Eof))
        .map(|token| (token.kind, token.text))
        .collect::<Vec<_>>();

    assert_eq!(
        tokens,
        vec![
            (TokenKind::Arrow, "->".to_string()),
            (TokenKind::FatArrow, "=>".to_string()),
            (TokenKind::DoubleColon, "::".to_string()),
            (TokenKind::EqualEqual, "==".to_string()),
            (TokenKind::BangEqual, "!=".to_string()),
            (TokenKind::LessEqual, "<=".to_string()),
            (TokenKind::ShiftLeft, "<<".to_string()),
            (TokenKind::GreaterEqual, ">=".to_string()),
            (TokenKind::ShiftRightLogical, ">>>".to_string()),
            (TokenKind::ShiftRight, ">>".to_string()),
            (TokenKind::Greater, ">".to_string()),
            (TokenKind::PipeGreater, "|>".to_string()),
            (TokenKind::Pipe, "|".to_string()),
            (TokenKind::Ampersand, "&".to_string()),
            (TokenKind::Caret, "^".to_string()),
            (TokenKind::Tilde, "~".to_string()),
        ]
    );
}

#[test]
fn nested_generic_closers_remain_type_syntax_next_to_shift_operators() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn choose(values: List<Receiver<Int>>) -> Result<Option<Int>, String>\n",
            "  Ok(Some((8 >> 1) + (8 >>> 1)))\n",
            "end\n",
        ),
    );

    let output = parse(&source);

    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    assert_eq!(
        first_function(&output).params[0].ty.as_deref(),
        Some("List<Receiver<Int>>")
    );
}

#[test]
fn reports_one_focused_diagnostic_for_each_malformed_prefixed_integer() {
    let cases = [
        (
            "0b",
            "binary integer literal requires at least one digit",
            3,
            5,
        ),
        ("0b102", "`2` is not a valid binary integer digit", 7, 8),
        ("0b1p0", "`p` is not a valid binary integer digit", 6, 7),
        ("0xg1", "`g` is not a valid hexadecimal integer digit", 5, 6),
        (
            "0B10",
            "uppercase binary integer literal prefix is unsupported",
            4,
            5,
        ),
        (
            "0B1P0",
            "uppercase binary integer literal prefix is unsupported",
            4,
            5,
        ),
        (
            "0x1_0",
            "digit separators are not supported in hexadecimal integer literals",
            6,
            7,
        ),
        (
            "0b1.0",
            "binary floating-point literals are unsupported",
            3,
            8,
        ),
        (
            "0x8000000000000000",
            "hexadecimal integer literal exceeds the maximum Int value 9223372036854775807",
            3,
            21,
        ),
    ];

    for (literal, message, start_column, end_column) in cases {
        let source = SourceFile::new("main.veln", format!("fn main() -> Int\n  {literal}\nend\n"));
        let output = parse(&source);
        assert_eq!(
            output.diagnostics.len(),
            1,
            "{literal}: {:#?}",
            output.diagnostics
        );
        let diagnostic = &output.diagnostics[0];
        assert_eq!(diagnostic.id, "parse.integer_literal", "{literal}");
        assert_eq!(diagnostic.message, message, "{literal}");
        assert_eq!(diagnostic.unexpected.text, literal, "{literal}");
        let span = diagnostic.span.as_ref().unwrap();
        assert_eq!(
            (span.start.line, span.start.column, span.end.column),
            (2, start_column, end_column),
            "{literal}"
        );
    }
}

#[test]
fn formatter_preserves_prefixed_integer_spelling_in_expressions_and_patterns() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn classify(value: Int) -> Int\n",
            "match value\n",
            "0x0A=>0b001010\n",
            "_=>0xCafe\n",
            "end\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    assert_eq!(
        format_tree(&output.tree),
        concat!(
            "fn classify(value: Int) -> Int\n",
            "\tmatch value\n",
            "\t\t0x0A => 0b001010\n",
            "\t\t_ => 0xCafe\n",
            "\tend\n",
            "end\n",
        )
    );
}

#[test]
fn exponent_float_candidates_keep_their_complete_token_boundaries() {
    let source = SourceFile::new(
        "numbers.veln",
        concat!(
            "1e3 1E+3 1.25e-2 1e2+3.0 123 ",
            "0x1.8p+1 0x.8P1 0x1.p0 0x1p2+3.0 0x1p+2-3.0 0x1e2 0x1e+2 ",
            "0x1.2+3.0 0x1_+2\n",
            "1e 1e+ 1.2e- 1e2f 1_e2 1_e+2 1_eE+2 1_eE2+3.0 ",
            "1.2_e3 1.2_e+3 1.e3 .5e1 ",
            "0x1p+ 0x1p- 0x1pP+2 0x1pP2+3.0 0x.p1 0x1.2 0X1p0 ",
            "0x1_p0 0x1_p+0 0x1.2_p+0 0x1p0f ",
            "0xg.p1 0x1g.p2 0X1.8P1\n",
        ),
    );
    let tokens = lex(&source)
        .tokens
        .into_iter()
        .filter(|token| {
            !matches!(
                token.kind,
                TokenKind::Whitespace | TokenKind::Newline | TokenKind::Eof
            )
        })
        .map(|token| (token.kind, token.text))
        .collect::<Vec<_>>();

    assert_eq!(
        tokens,
        vec![
            (TokenKind::Float, "1e3".into()),
            (TokenKind::Float, "1E+3".into()),
            (TokenKind::Float, "1.25e-2".into()),
            (TokenKind::Float, "1e2".into()),
            (TokenKind::Plus, "+".into()),
            (TokenKind::Float, "3.0".into()),
            (TokenKind::Int, "123".into()),
            (TokenKind::Float, "0x1.8p+1".into()),
            (TokenKind::Float, "0x.8P1".into()),
            (TokenKind::Float, "0x1.p0".into()),
            (TokenKind::Float, "0x1p2".into()),
            (TokenKind::Plus, "+".into()),
            (TokenKind::Float, "3.0".into()),
            (TokenKind::Float, "0x1p+2".into()),
            (TokenKind::Minus, "-".into()),
            (TokenKind::Float, "3.0".into()),
            (TokenKind::Int, "0x1e2".into()),
            (TokenKind::Int, "0x1e".into()),
            (TokenKind::Plus, "+".into()),
            (TokenKind::Int, "2".into()),
            (TokenKind::Float, "0x1.2".into()),
            (TokenKind::Plus, "+".into()),
            (TokenKind::Float, "3.0".into()),
            (TokenKind::MalformedInt, "0x1_".into()),
            (TokenKind::Plus, "+".into()),
            (TokenKind::Int, "2".into()),
            (TokenKind::Float, "1e".into()),
            (TokenKind::Float, "1e+".into()),
            (TokenKind::Float, "1.2e-".into()),
            (TokenKind::Float, "1e2f".into()),
            (TokenKind::Float, "1_e2".into()),
            (TokenKind::Float, "1_e+2".into()),
            (TokenKind::Float, "1_eE+2".into()),
            (TokenKind::Float, "1_eE2".into()),
            (TokenKind::Plus, "+".into()),
            (TokenKind::Float, "3.0".into()),
            (TokenKind::Float, "1.2_e3".into()),
            (TokenKind::Float, "1.2_e+3".into()),
            (TokenKind::Float, "1.e3".into()),
            (TokenKind::Float, ".5e1".into()),
            (TokenKind::Float, "0x1p+".into()),
            (TokenKind::Float, "0x1p-".into()),
            (TokenKind::Float, "0x1pP+2".into()),
            (TokenKind::Float, "0x1pP2".into()),
            (TokenKind::Plus, "+".into()),
            (TokenKind::Float, "3.0".into()),
            (TokenKind::Float, "0x.p1".into()),
            (TokenKind::Float, "0x1.2".into()),
            (TokenKind::Float, "0X1p0".into()),
            (TokenKind::Float, "0x1_p0".into()),
            (TokenKind::Float, "0x1_p+0".into()),
            (TokenKind::Float, "0x1.2_p+0".into()),
            (TokenKind::Float, "0x1p0f".into()),
            (TokenKind::Float, "0xg.p1".into()),
            (TokenKind::Float, "0x1g.p2".into()),
            (TokenKind::Float, "0X1.8P1".into()),
        ]
    );
}

#[test]
fn exponent_float_syntax_errors_are_focused_on_the_complete_candidate() {
    for literal in [
        "1e",
        "1e+",
        "1.2e-",
        "1e2f",
        "1_e2",
        "1_e+2",
        "1.2_e3",
        "1.2_e+3",
        "1.e3",
        ".5e1",
        "0x1p+",
        "0x.p1",
        "0x1.2",
        "0X1p0",
        "0x1_p0",
        "0x1_p+0",
        "0x1.2_p+0",
        "0x1p0f",
        "0xg.p1",
        "0x1g.p2",
        "0X1.8P1",
    ] {
        let source = SourceFile::new(
            "main.veln",
            format!("fn main() -> Float\n  {literal}\nend\n"),
        );
        let output = parse(&source);
        assert_eq!(
            output.diagnostics.len(),
            1,
            "{literal}: {:#?}",
            output.diagnostics
        );
        let diagnostic = &output.diagnostics[0];
        assert_eq!(diagnostic.id, "parse.float_literal", "{literal}");
        assert_eq!(
            diagnostic.message, "Float literal has invalid syntax",
            "{literal}"
        );
        assert_eq!(diagnostic.parser_context, "float_literal", "{literal}");
        assert_eq!(diagnostic.unexpected.kind, "float", "{literal}");
        assert_eq!(diagnostic.unexpected.text, literal, "{literal}");
        assert_eq!(
            diagnostic.expected,
            vec!["decimal or hexadecimal Float literal"],
            "{literal}"
        );
        assert_eq!(
            diagnostic.recovery.strategy,
            RecoveryStrategy::None,
            "{literal}"
        );
        assert_eq!(diagnostic.recovery.anchor, None, "{literal}");
        assert_eq!(diagnostic.recovery.dropped_token_count, 0, "{literal}");
        assert!(diagnostic.repair_candidates.is_empty(), "{literal}");
        let span = diagnostic.span.as_ref().unwrap();
        assert_eq!(
            (span.start.offset, span.end.offset),
            (21, 21 + literal.len()),
            "{literal}"
        );
    }
}

#[test]
fn formatter_preserves_exponent_spelling_in_expressions_and_patterns() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn classify(value: Float) -> Float\n",
            "match value\n",
            "0x1.8p+1=>1E+3\n",
            "_=>-0x.8P1\n",
            "end\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn classify(value: Float) -> Float\n",
            "\tmatch value\n",
            "\t\t0x1.8p+1 => 1E+3\n",
            "\t\t_ => -0x.8P1\n",
            "\tend\n",
            "end\n",
        )
    );
    let reparsed = parse(&SourceFile::new("main.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}
