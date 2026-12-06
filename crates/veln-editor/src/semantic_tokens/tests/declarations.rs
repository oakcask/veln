use super::super::*;
use super::collect_text;

#[test]
fn collector_classifies_declarations_references_holes_and_prelude_calls() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "mod app.core\n",
            "use stdio\n",
            "test parses(value: Int) -> result: Result<Int, String> effects [stdio]\n",
            "  let next: Int = int_to_string(value)\n",
            "  _todo satisfy candidate => candidate > 0\n",
            "end\n",
        ),
    );

    let tokens = collect_text(&source);

    assert!(
        tokens.contains(&(
            "core".to_string(),
            SemanticTokenType::Namespace,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .bits()
        ))
    );
    assert!(
        tokens.contains(&(
            "parses".to_string(),
            SemanticTokenType::Function,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .with(SemanticTokenModifier::Test)
                .bits()
        ))
    );
    assert!(
        tokens.contains(&(
            "value".to_string(),
            SemanticTokenType::Parameter,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .with(SemanticTokenModifier::Readonly)
                .bits()
        ))
    );
    assert!(
        tokens.contains(&(
            "result".to_string(),
            SemanticTokenType::Variable,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .with(SemanticTokenModifier::Readonly)
                .with(SemanticTokenModifier::Result)
                .bits()
        ))
    );
    assert!(
        tokens.contains(&(
            "int_to_string".to_string(),
            SemanticTokenType::Function,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::DefaultLibrary)
                .bits()
        ))
    );
    assert!(
        tokens.contains(&(
            "_todo".to_string(),
            SemanticTokenType::Variable,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Hole)
                .bits()
        ))
    );
    assert!(tokens.contains(&(
        "satisfy".to_string(),
        SemanticTokenType::Keyword,
        SemanticTokenModifiers::empty().bits()
    )));
}

#[test]
fn collector_classifies_complete_prefixed_integers_as_numbers() {
    let source = SourceFile::new("main.veln", "fn values() -> Int\n  0b00101 + 0xCafe\nend\n");

    let tokens = collect_text(&source);

    for literal in ["0b00101", "0xCafe"] {
        assert!(tokens.contains(&(
            literal.to_string(),
            SemanticTokenType::Number,
            SemanticTokenModifiers::empty().bits(),
        )));
    }
}

#[test]
fn collector_classifies_exponent_float_literals_as_complete_numbers() {
    let source = SourceFile::new(
        "main.veln",
        "fn values() -> Float\n  1.25e-2 + 0x1.8p+1\nend\n",
    );

    let tokens = collect_text(&source);

    for literal in ["1.25e-2", "0x1.8p+1"] {
        assert!(tokens.contains(&(
            literal.to_string(),
            SemanticTokenType::Number,
            SemanticTokenModifiers::empty().bits(),
        )));
    }
}

#[test]
fn collector_classifies_variadic_parameter_names_like_parameters() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn collect(values: ...String) -> String\n",
            "  values\n",
            "end\n",
        ),
    );

    let tokens = collect_text(&source);

    assert!(
        tokens.contains(&(
            "values".to_string(),
            SemanticTokenType::Parameter,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .with(SemanticTokenModifier::Readonly)
                .bits()
        ))
    );
    assert!(
        tokens.contains(&(
            "values".to_string(),
            SemanticTokenType::Parameter,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Readonly)
                .bits()
        ))
    );
    assert!(tokens.contains(&(
        "String".to_string(),
        SemanticTokenType::Type,
        SemanticTokenModifiers::empty().bits()
    )));
}

#[test]
fn collector_classifies_schema_declarations_and_format_clauses() {
    let source = SourceFile::new(
        "schema.veln",
        concat!(
            "pub schema Http2FrameHeader\n",
            "  format binary\n",
            "\n",
            "  length: UInt24be\n",
            "  padding_length: UInt8 where padding_length <= length\n",
            "  stream_reserved: ReservedBits(1, 0)\n",
            "  settings: Repeat(length - padding_length, UInt16be)\n",
            "end\n",
        ),
    );

    let tokens = collect_text(&source);

    assert!(tokens.contains(&(
        "schema".to_string(),
        SemanticTokenType::Keyword,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(
        tokens.contains(&(
            "Http2FrameHeader".to_string(),
            SemanticTokenType::Type,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .bits()
        ))
    );
    assert!(tokens.contains(&(
        "format".to_string(),
        SemanticTokenType::Keyword,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(tokens.contains(&(
        "binary".to_string(),
        SemanticTokenType::EnumMember,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(tokens.contains(&(
        "where".to_string(),
        SemanticTokenType::Keyword,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(tokens.contains(&(
        "ReservedBits".to_string(),
        SemanticTokenType::Type,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(tokens.contains(&(
        "Repeat".to_string(),
        SemanticTokenType::Type,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(tokens.contains(&(
        "length".to_string(),
        SemanticTokenType::Property,
        SemanticTokenModifiers::empty().bits()
    )));
}

#[test]
fn collector_classifies_schema_member_alias_declarations() {
    let source = SourceFile::new(
        "facade.veln",
        "use wire\n\npub schema PublicPacket = wire::Packet\n",
    );

    let tokens = collect_text(&source);

    assert!(tokens.contains(&(
        "schema".to_string(),
        SemanticTokenType::Keyword,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(
        tokens.contains(&(
            "PublicPacket".to_string(),
            SemanticTokenType::Type,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .bits()
        ))
    );
}

#[test]
fn collector_marks_public_type_names_as_declarations() {
    let source = SourceFile::new(
        "facade.veln",
        "use implementation\n\npub type Document = implementation::Document\n",
    );

    let tokens = collect_text(&source);

    assert!(
        tokens.contains(&(
            "Document".to_string(),
            SemanticTokenType::Type,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .bits()
        ))
    );
}

#[path = "declarations/callsites.rs"]
mod callsites;
#[path = "declarations/handlers.rs"]
mod handlers;
