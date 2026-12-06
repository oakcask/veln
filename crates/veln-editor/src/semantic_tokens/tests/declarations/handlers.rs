use super::*;

#[test]
fn collector_classifies_handler_declarations() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "pub handler ask(ctx: Int) for Ask effects [stdio]\n",
            "  value(item) => provide_value(ctx, item)\n",
            "end\n",
            "\n",
            "fn provide_value(ctx: Int, item: Int) -> Int\n",
            "  ctx + item\n",
            "end\n",
        ),
    );

    let tokens = collect_text(&source);

    assert!(tokens.contains(&(
        "handler".to_string(),
        SemanticTokenType::Keyword,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(
        tokens.contains(&(
            "ask".to_string(),
            SemanticTokenType::Function,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .bits()
        ))
    );
    assert!(
        tokens.contains(&(
            "ctx".to_string(),
            SemanticTokenType::Parameter,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .with(SemanticTokenModifier::Readonly)
                .bits()
        ))
    );
    assert!(tokens.contains(&(
        "for".to_string(),
        SemanticTokenType::Keyword,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(tokens.contains(&(
        "Ask".to_string(),
        SemanticTokenType::EnumMember,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(tokens.contains(&(
        "stdio".to_string(),
        SemanticTokenType::EnumMember,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(tokens.contains(&(
        "value".to_string(),
        SemanticTokenType::Property,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(
        tokens.contains(&(
            "item".to_string(),
            SemanticTokenType::Parameter,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Declaration)
                .with(SemanticTokenModifier::Readonly)
                .bits()
        ))
    );
    assert!(tokens.contains(&(
        "provide_value".to_string(),
        SemanticTokenType::Function,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(
        tokens.contains(&(
            "item".to_string(),
            SemanticTokenType::Parameter,
            SemanticTokenModifiers::empty()
                .with(SemanticTokenModifier::Readonly)
                .bits()
        ))
    );
}

#[test]
fn collector_classifies_multiline_handler_operation_clause_bodies() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  pick(value: Bool) -> Int\n",
            "  fallback() -> Int\n",
            "end\n",
            "\n",
            "handler choose() for Choose\n",
            "  pick(value) => match value\n",
            "    true => value\n",
            "    false => match value\n",
            "      true => value\n",
            "      false => 0\n",
            "    end\n",
            "  end\n",
            "  fallback() => 1\n",
            "end\n",
        ),
    );

    let tokens = collect_text(&source);
    let readonly_parameter = SemanticTokenModifiers::empty()
        .with(SemanticTokenModifier::Readonly)
        .bits();

    assert!(
        tokens
            .iter()
            .filter(|(text, kind, modifiers)| {
                text == "value"
                    && *kind == SemanticTokenType::Parameter
                    && *modifiers == readonly_parameter
            })
            .count()
            >= 4
    );
    assert!(tokens.contains(&(
        "fallback".to_string(),
        SemanticTokenType::Property,
        SemanticTokenModifiers::empty().bits()
    )));
}

#[test]
fn collector_bounds_handler_operation_cleanup_regions() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "effect Resource\n",
            "  access(value: Int) -> Int\n",
            "  fallback() -> Int\n",
            "end\n",
            "\n",
            "handler resource() for Resource\n",
            "  access(value) => begin\n",
            "    defer release(value)\n",
            "    value\n",
            "  end\n",
            "  fallback() => 0\n",
            "end\n",
        ),
    );

    let tokens = collect_text(&source);
    let readonly_parameter = SemanticTokenModifiers::empty()
        .with(SemanticTokenModifier::Readonly)
        .bits();

    assert!(tokens.contains(&(
        "value".to_string(),
        SemanticTokenType::Parameter,
        readonly_parameter
    )));
    assert!(tokens.contains(&(
        "fallback".to_string(),
        SemanticTokenType::Property,
        SemanticTokenModifiers::empty().bits()
    )));
}

#[test]
fn collector_bounds_handler_operation_clause_else_if_bodies() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  pick(value: Int) -> Int\n",
            "  fallback() -> Int\n",
            "end\n",
            "\n",
            "handler choose() for Choose\n",
            "  pick(value) => if value == 0\n",
            "    value\n",
            "  else if value == 1\n",
            "    value\n",
            "  else\n",
            "    value\n",
            "  end\n",
            "  fallback() => 1\n",
            "end\n",
        ),
    );

    let tokens = collect_text(&source);
    let readonly_parameter = SemanticTokenModifiers::empty()
        .with(SemanticTokenModifier::Readonly)
        .bits();

    assert!(
        tokens
            .iter()
            .filter(|(text, kind, modifiers)| {
                text == "value"
                    && *kind == SemanticTokenType::Parameter
                    && *modifiers == readonly_parameter
            })
            .count()
            >= 5
    );
    assert!(tokens.contains(&(
        "fallback".to_string(),
        SemanticTokenType::Property,
        SemanticTokenModifiers::empty().bits()
    )));
}

#[test]
fn collector_keeps_satisfy_arrow_inside_handler_operation_clause_body() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  pick(value: Int) -> Int\n",
            "  fallback() -> Int\n",
            "end\n",
            "\n",
            "handler choose() for Choose\n",
            "  pick(value) => _choice satisfy candidate => candidate == value\n",
            "  fallback() => 0\n",
            "end\n",
        ),
    );

    let tokens = collect_text(&source);
    let readonly_parameter = SemanticTokenModifiers::empty()
        .with(SemanticTokenModifier::Readonly)
        .bits();

    assert!(tokens.contains(&(
        "candidate".to_string(),
        SemanticTokenType::Variable,
        SemanticTokenModifiers::empty().bits()
    )));
    assert!(tokens.contains(&(
        "value".to_string(),
        SemanticTokenType::Parameter,
        readonly_parameter
    )));
    assert!(tokens.contains(&(
        "fallback".to_string(),
        SemanticTokenType::Property,
        SemanticTokenModifiers::empty().bits()
    )));
}
