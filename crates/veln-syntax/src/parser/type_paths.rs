use super::*;

pub(super) fn type_paths_from_tokens(
    source: &SourceFile,
    tokens: &[Token],
) -> Vec<TypePathSegments> {
    // Metadata scanning needs individual closing angles, just like the type
    // argument parser. Otherwise a packed `>>` or `>>>` makes a nested nominal
    // application look unapplied and silently prevents checked call lowering.
    let expanded = tokens
        .iter()
        .any(|token| closing_angle_count(token.kind) > 1)
        .then(|| {
            let mut expanded = Vec::with_capacity(tokens.len());
            for token in tokens {
                let count = closing_angle_count(token.kind);
                if count > 1 {
                    expanded.extend((0..count).map(|offset| Token {
                        kind: TokenKind::Greater,
                        text: ">".to_string(),
                        range: TextRange::new(
                            token.range.start + offset,
                            token.range.start + offset + 1,
                        ),
                    }));
                } else {
                    expanded.push(token.clone());
                }
            }
            expanded
        });
    let tokens = expanded.as_deref().unwrap_or(tokens);
    let mut paths = Vec::new();
    let mut cursor = 0usize;
    while cursor < tokens.len() {
        if tokens[cursor].kind == TokenKind::Effects {
            cursor = skip_effect_clause(tokens, cursor);
            continue;
        }
        if !is_type_path_segment(&tokens[cursor]) {
            cursor += 1;
            continue;
        }

        let scanned = scan_type_path(source, tokens, cursor);
        cursor = scanned.next_cursor;
        if let Some(path) = scanned.path {
            paths.push(path);
        }
    }
    paths
}

struct ScannedTypePath {
    path: Option<TypePathSegments>,
    next_cursor: usize,
}

fn scan_type_path(source: &SourceFile, tokens: &[Token], cursor: usize) -> ScannedTypePath {
    if tokens.get(cursor + 1).map(|token| token.kind) == Some(TokenKind::DoubleColon) {
        return scan_qualified_type_path(source, tokens, cursor);
    }
    ScannedTypePath {
        path: scan_unqualified_type_path(source, tokens, cursor),
        next_cursor: cursor + 1,
    }
}

fn scan_unqualified_type_path(
    source: &SourceFile,
    tokens: &[Token],
    cursor: usize,
) -> Option<TypePathSegments> {
    if tokens.get(cursor + 1).map(|token| token.kind) == Some(TokenKind::Less) {
        let (type_argument_count, application_end) = generic_application(tokens, cursor + 1)?;
        if tokens.get(application_end).map(|token| token.kind) == Some(TokenKind::DoubleColon) {
            return None;
        }
        return Some(build_type_path(
            source,
            tokens,
            cursor,
            application_end,
            vec![tokens[cursor].text.clone()],
            vec![source.span(tokens[cursor].range)],
            type_argument_count,
        ));
    }
    if tokens.get(cursor.wrapping_sub(1)).map(|token| token.kind) == Some(TokenKind::DoubleColon)
        || tokens.get(cursor + 1).map(|token| token.kind) == Some(TokenKind::Colon)
    {
        return None;
    }
    Some(build_type_path(
        source,
        tokens,
        cursor,
        cursor + 1,
        vec![tokens[cursor].text.clone()],
        vec![source.span(tokens[cursor].range)],
        0,
    ))
}

fn scan_qualified_type_path(
    source: &SourceFile,
    tokens: &[Token],
    path_start: usize,
) -> ScannedTypePath {
    let mut segments = vec![tokens[path_start].text.clone()];
    let mut segment_spans = vec![source.span(tokens[path_start].range)];
    let mut cursor = path_start + 2;
    while let Some(token) = tokens
        .get(cursor)
        .filter(|token| is_type_path_segment(token))
    {
        segments.push(token.text.clone());
        segment_spans.push(source.span(token.range));
        cursor += 1;
        if tokens.get(cursor).map(|token| token.kind) != Some(TokenKind::DoubleColon) {
            break;
        }
        cursor += 1;
    }

    let path = (segments.len() > 1).then(|| {
        let (type_argument_count, application_end) = generic_application_after(tokens, cursor);
        build_type_path(
            source,
            tokens,
            path_start,
            application_end,
            segments,
            segment_spans,
            type_argument_count,
        )
    });
    ScannedTypePath {
        path,
        next_cursor: cursor,
    }
}

fn generic_application_after(tokens: &[Token], cursor: usize) -> (usize, usize) {
    if tokens.get(cursor).map(|token| token.kind) == Some(TokenKind::Less) {
        generic_application(tokens, cursor).unwrap_or((0, cursor))
    } else {
        (0, cursor)
    }
}

fn build_type_path(
    source: &SourceFile,
    tokens: &[Token],
    path_start: usize,
    application_end: usize,
    segments: Vec<String>,
    segment_spans: Vec<SourceSpan>,
    type_argument_count: usize,
) -> TypePathSegments {
    let fallback = segments.join("::");
    TypePathSegments {
        segments,
        segment_spans,
        type_argument_count,
        application_span: source.span(TextRange::new(
            tokens[path_start].range.start,
            tokens[application_end.saturating_sub(1)].range.end,
        )),
        written: bounded_type_application_text(tokens, path_start, application_end, &fallback),
    }
}

pub(super) fn bounded_type_application_text(
    tokens: &[Token],
    start: usize,
    end: usize,
    fallback: &str,
) -> String {
    const MAX_WRITTEN_TYPE_BYTES: usize = 256;
    let mut parts = Vec::new();
    let mut bytes = 0usize;
    for token in &tokens[start..end] {
        bytes += token.text.len();
        if bytes > MAX_WRITTEN_TYPE_BYTES {
            return fallback.to_string();
        }
        parts.push(token.text.clone());
    }
    normalize_type_text(parts)
}

fn generic_application(tokens: &[Token], opener: usize) -> Option<(usize, usize)> {
    // A nominal argument can itself contain callback parameters, record
    // fields, or effect lists. Only commas at this application's own delimiter
    // level separate its arguments; inner nominal applications are scanned
    // independently and retain their own arities.
    let mut delimiters = Vec::new();
    let mut argument_count = 1usize;
    for (index, token) in tokens.iter().enumerate().skip(opener) {
        match token.kind {
            TokenKind::Less | TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => {
                delimiters.push(token.kind);
            }
            TokenKind::Greater | TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket => {
                let opener = match token.kind {
                    TokenKind::Greater => TokenKind::Less,
                    TokenKind::RParen => TokenKind::LParen,
                    TokenKind::RBrace => TokenKind::LBrace,
                    TokenKind::RBracket => TokenKind::LBracket,
                    _ => unreachable!(),
                };
                if delimiters.pop() != Some(opener) {
                    return None;
                }
                if delimiters.is_empty() {
                    return Some((argument_count, index + 1));
                }
            }
            TokenKind::Comma if delimiters.len() == 1 => argument_count += 1,
            _ => {}
        }
    }
    None
}

pub(super) fn skip_effect_clause(tokens: &[Token], cursor: usize) -> usize {
    let mut cursor = cursor + 1;
    if tokens.get(cursor).map(|token| token.kind) != Some(TokenKind::LBracket) {
        return cursor;
    }
    cursor += 1;
    let mut depth = 1usize;
    while let Some(token) = tokens.get(cursor) {
        match token.kind {
            TokenKind::LBracket => depth += 1,
            TokenKind::RBracket => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return cursor + 1;
                }
            }
            _ => {}
        }
        cursor += 1;
    }
    cursor
}

pub(super) fn is_type_path_segment(token: &Token) -> bool {
    matches!(
        token.kind,
        TokenKind::Ident | TokenKind::Callsite | TokenKind::Hole
    )
}

// Effect entries are not ordinary type paths. Retain their token spans before
// normalizing type text so local diagnostics also work across whitespace and
// line boundaries.
pub(super) fn annotation_effect_spans(
    source: &SourceFile,
    tokens: &[Token],
) -> Vec<(String, SourceSpan)> {
    let mut entries = Vec::new();
    let mut cursor = 0;
    while cursor < tokens.len() {
        if tokens[cursor].kind != TokenKind::Effects
            || tokens
                .get(cursor + 1)
                .is_none_or(|t| t.kind != TokenKind::LBracket)
        {
            cursor += 1;
            continue;
        }
        cursor += 2;
        while cursor < tokens.len() && tokens[cursor].kind != TokenKind::RBracket {
            let start = cursor;
            while cursor < tokens.len()
                && !matches!(tokens[cursor].kind, TokenKind::Comma | TokenKind::RBracket)
            {
                cursor += 1;
            }
            if cursor > start {
                entries.push((
                    tokens[start..cursor]
                        .iter()
                        .map(|t| t.text.as_str())
                        .collect(),
                    source.span(tokens[start].range.cover(tokens[cursor - 1].range)),
                ));
            }
            if tokens
                .get(cursor)
                .is_some_and(|t| t.kind == TokenKind::Comma)
            {
                cursor += 1;
            }
        }
    }
    entries
}
