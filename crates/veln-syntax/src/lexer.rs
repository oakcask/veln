use veln_literals::{IntegerLiteralError, parse_integer_literal};
use veln_source::{SourceFile, TextRange};

use crate::{
    LINE_COMMENT_START, Lexed, PUBLIC_KEYWORDS, PUBLIC_PUNCTUATION, STRING_DELIMITER,
    STRING_ESCAPE, Token, TokenKind,
};

type CharIter<'a> = std::iter::Peekable<std::str::CharIndices<'a>>;

pub fn lex(source: &SourceFile) -> Lexed {
    let text = source.text();
    let mut tokens = Vec::new();
    let mut chars = text.char_indices().peekable();

    while let Some((start, ch)) = chars.next() {
        match ch {
            ' ' | '\t' | '\r' => tokens.push(read_whitespace(text, start, ch, &mut chars)),
            '\n' => tokens.push(token(TokenKind::Newline, "\n", start, start + 1)),
            LINE_COMMENT_START => tokens.push(read_comment(text, start, &mut chars)),
            STRING_DELIMITER => tokens.push(read_string(text, start, &mut chars)),
            '0'..='9' => tokens.push(read_number(text, start, ch, &mut chars)),
            'A'..='Z' | 'a'..='z' => {
                tokens.push(read_ident_or_keyword(text, start, ch, &mut chars))
            }
            '_' => tokens.push(read_underscore_or_ident(text, start, &mut chars)),
            '.' if chars.peek().is_some_and(|(_, next)| next.is_ascii_digit()) => {
                tokens.push(read_leading_dot_float_candidate(text, start, &mut chars))
            }
            _ => tokens.push(read_symbol_token(start, ch, &mut chars)),
        }
    }

    tokens.push(Token::eof(source.len()));
    Lexed { tokens }
}

fn read_whitespace(text: &str, start: usize, first: char, chars: &mut CharIter<'_>) -> Token {
    let mut end = start + first.len_utf8();
    while let Some((index, next)) = chars.peek().copied() {
        if matches!(next, ' ' | '\t' | '\r') {
            chars.next();
            end = index + next.len_utf8();
        } else {
            break;
        }
    }
    Token {
        kind: TokenKind::Whitespace,
        text: text[start..end].to_string(),
        range: TextRange::new(start, end),
    }
}

fn read_comment(text: &str, start: usize, chars: &mut CharIter<'_>) -> Token {
    let mut end = start;
    while let Some((index, next)) = chars.peek().copied() {
        if next == '\n' {
            break;
        }
        chars.next();
        end = index + next.len_utf8();
    }
    Token {
        kind: TokenKind::Comment,
        text: text[start..end].to_string(),
        range: TextRange::new(start, end),
    }
}

fn read_string(text: &str, start: usize, chars: &mut CharIter<'_>) -> Token {
    let mut end = start + 1;
    let mut escaped = false;
    for (index, ch) in chars.by_ref() {
        end = index + ch.len_utf8();
        if escaped {
            escaped = false;
            continue;
        }
        if ch == STRING_ESCAPE {
            escaped = true;
        } else if ch == STRING_DELIMITER {
            break;
        }
    }
    Token {
        kind: TokenKind::String,
        text: text[start..end].to_string(),
        range: TextRange::new(start, end),
    }
}

fn read_number(text: &str, start: usize, first: char, chars: &mut CharIter<'_>) -> Token {
    if first == '0'
        && chars
            .peek()
            .is_some_and(|(_, next)| matches!(*next, 'b' | 'B' | 'x' | 'X'))
    {
        return read_prefixed_number_candidate(text, start, first, chars);
    }

    read_decimal_number(text, start, first, chars)
}

fn read_prefixed_number_candidate(
    text: &str,
    start: usize,
    first: char,
    chars: &mut CharIter<'_>,
) -> Token {
    let mut end = start + first.len_utf8();
    let prefix = chars.peek().map(|(_, next)| *next);
    consume_next(chars, &mut end);
    if matches!(prefix, Some('x' | 'X'))
        && consume_hex_exponent_candidate(text, start, &mut end, chars)
    {
        return token(TokenKind::Float, &text[start..end], start, end);
    }
    if prefix == Some('x') {
        consume_while(chars, &mut end, |next| next.is_ascii_hexdigit());
        let has_point = consume_hex_point(chars, &mut end);
        let has_exponent = consume_exponent(chars, &mut end, 'p', 'P');
        if has_point || has_exponent {
            if !consume_malformed_exponent_suffix(text, start, &mut end, chars, 'p', 'P') {
                consume_while(chars, &mut end, |next| {
                    next.is_ascii_alphanumeric() || next == '_'
                });
            }
            return token(TokenKind::Float, &text[start..end], start, end);
        }
        if chars.peek().is_some_and(|(_, next)| *next == '_') {
            if !consume_malformed_exponent_suffix(text, start, &mut end, chars, 'p', 'P') {
                consume_while(chars, &mut end, |next| {
                    next.is_ascii_alphanumeric() || next == '_'
                });
            }
            let candidate = &text[start..end];
            let kind = if candidate[2..]
                .bytes()
                .any(|byte| matches!(byte, b'p' | b'P'))
            {
                TokenKind::Float
            } else {
                TokenKind::MalformedInt
            };
            return token(kind, candidate, start, end);
        }
        consume_while(chars, &mut end, |next| {
            next.is_ascii_alphanumeric() || next == '_'
        });
    } else {
        consume_while(chars, &mut end, |next| {
            next.is_ascii_alphanumeric() || next == '_'
        });
        consume_fraction(chars, &mut end);
    }

    let candidate = &text[start..end];
    let kind = if matches!(prefix, Some('x' | 'X'))
        && candidate[2..]
            .bytes()
            .any(|byte| matches!(byte, b'p' | b'P'))
    {
        TokenKind::Float
    } else {
        match parse_integer_literal(candidate) {
            Ok(_) | Err(IntegerLiteralError::OutOfRange { .. }) => TokenKind::Int,
            Err(_) => TokenKind::MalformedInt,
        }
    };
    token(kind, candidate, start, end)
}

fn consume_hex_exponent_candidate(
    text: &str,
    start: usize,
    end: &mut usize,
    chars: &mut CharIter<'_>,
) -> bool {
    let mut lookahead = chars.clone();
    let mut candidate_end = *end;
    consume_while(&mut lookahead, &mut candidate_end, |next| {
        next.is_ascii_alphanumeric() || next == '_'
    });
    let marker_before_point = text[start..candidate_end].contains(['p', 'P']);
    if !marker_before_point && lookahead.peek().is_some_and(|(_, next)| *next == '.') {
        consume_next(&mut lookahead, &mut candidate_end);
        consume_while(&mut lookahead, &mut candidate_end, |next| {
            next.is_ascii_alphanumeric() || next == '_'
        });
    }

    let candidate = &text[start..candidate_end];
    let Some(marker) = candidate.rfind(['p', 'P']) else {
        return false;
    };
    let exponent_has_digit = candidate[marker + 1..]
        .bytes()
        .any(|byte| byte.is_ascii_digit());
    if !exponent_has_digit
        && lookahead
            .peek()
            .is_some_and(|(_, next)| matches!(*next, '+' | '-'))
    {
        consume_next(&mut lookahead, &mut candidate_end);
        consume_while(&mut lookahead, &mut candidate_end, |next| {
            next.is_ascii_alphanumeric() || next == '_'
        });
    }

    *chars = lookahead;
    *end = candidate_end;
    true
}

fn read_decimal_number(text: &str, start: usize, first: char, chars: &mut CharIter<'_>) -> Token {
    let mut end = start + first.len_utf8();
    consume_while(chars, &mut end, |next| next.is_ascii_digit());
    let has_fraction = consume_fraction(chars, &mut end);
    let malformed_trailing_point =
        !has_fraction && chars.peek().is_some_and(|(_, next)| *next == '.') && {
            let mut lookahead = chars.clone();
            lookahead.next();
            lookahead
                .peek()
                .is_some_and(|(_, next)| matches!(*next, 'e' | 'E'))
        };
    if malformed_trailing_point {
        consume_next(chars, &mut end);
    }
    let has_exponent = consume_exponent(chars, &mut end, 'e', 'E');
    if has_exponent {
        consume_while(chars, &mut end, |next| {
            next.is_ascii_alphanumeric() || next == '_'
        });
    } else {
        consume_malformed_exponent_suffix(text, start, &mut end, chars, 'e', 'E');
    }
    let kind = if has_fraction
        || malformed_trailing_point
        || has_exponent
        || text[start..end].contains('_')
    {
        TokenKind::Float
    } else {
        TokenKind::Int
    };
    token(kind, &text[start..end], start, end)
}

fn read_leading_dot_float_candidate(text: &str, start: usize, chars: &mut CharIter<'_>) -> Token {
    let mut end = start + 1;
    consume_while(chars, &mut end, |next| next.is_ascii_digit());
    if consume_exponent(chars, &mut end, 'e', 'E') {
        consume_while(chars, &mut end, |next| {
            next.is_ascii_alphanumeric() || next == '_'
        });
    }
    token(TokenKind::Float, &text[start..end], start, end)
}

fn consume_hex_point(chars: &mut CharIter<'_>, end: &mut usize) -> bool {
    if !chars.peek().is_some_and(|(_, next)| *next == '.') {
        return false;
    }
    consume_next(chars, end);
    consume_while(chars, end, |next| next.is_ascii_hexdigit());
    true
}

fn consume_exponent(chars: &mut CharIter<'_>, end: &mut usize, lower: char, upper: char) -> bool {
    if !chars
        .peek()
        .is_some_and(|(_, next)| matches!(*next, ch if ch == lower || ch == upper))
    {
        return false;
    }
    consume_next(chars, end);
    if chars
        .peek()
        .is_some_and(|(_, next)| matches!(*next, '+' | '-'))
    {
        consume_next(chars, end);
    }
    consume_while(chars, end, |next| next.is_ascii_digit());
    true
}

fn consume_malformed_exponent_suffix(
    text: &str,
    start: usize,
    end: &mut usize,
    chars: &mut CharIter<'_>,
    lower: char,
    upper: char,
) -> bool {
    let prefix = &text[start..*end];
    let marker = prefix.rfind([lower, upper]);
    let mut saw_marker = marker.is_some();
    let mut exponent_has_digit = marker.is_some_and(|offset| {
        prefix[offset + 1..]
            .bytes()
            .any(|byte| byte.is_ascii_digit())
    });
    let mut lookahead = chars.clone();
    let mut candidate_end = *end;
    while let Some((index, next)) = lookahead.peek().copied() {
        if !next.is_ascii_alphanumeric() && next != '_' {
            break;
        }
        lookahead.next();
        candidate_end = index + next.len_utf8();
        if next == lower || next == upper {
            saw_marker = true;
            exponent_has_digit = false;
        } else if saw_marker && next.is_ascii_digit() {
            exponent_has_digit = true;
        }
    }
    if !saw_marker {
        return false;
    }
    if !exponent_has_digit
        && lookahead
            .peek()
            .is_some_and(|(_, next)| matches!(*next, '+' | '-'))
    {
        let (index, sign) = lookahead.next().expect("peeked exponent sign");
        candidate_end = index + sign.len_utf8();
        while let Some((index, next)) = lookahead.peek().copied() {
            if !next.is_ascii_alphanumeric() && next != '_' {
                break;
            }
            lookahead.next();
            candidate_end = index + next.len_utf8();
        }
    }
    *chars = lookahead;
    *end = candidate_end;
    true
}

fn consume_fraction(chars: &mut CharIter<'_>, end: &mut usize) -> bool {
    if !chars.peek().is_some_and(|(_, next)| *next == '.') {
        return false;
    }

    let mut lookahead = chars.clone();
    lookahead.next();
    if !lookahead
        .peek()
        .is_some_and(|(_, next)| next.is_ascii_digit())
    {
        return false;
    }

    consume_next(chars, end);
    consume_while(chars, end, |next| next.is_ascii_digit());
    true
}

fn consume_while(chars: &mut CharIter<'_>, end: &mut usize, predicate: impl Fn(char) -> bool) {
    while chars.peek().is_some_and(|(_, next)| predicate(*next)) {
        consume_next(chars, end);
    }
}

fn consume_next(chars: &mut CharIter<'_>, end: &mut usize) {
    let (index, next) = chars
        .next()
        .expect("peeked character must remain available");
    *end = index + next.len_utf8();
}

fn read_ident_or_keyword(text: &str, start: usize, first: char, chars: &mut CharIter<'_>) -> Token {
    let mut end = start + first.len_utf8();
    while let Some((index, next)) = chars.peek().copied() {
        if is_ident_continue(next) {
            chars.next();
            end = index + next.len_utf8();
        } else {
            break;
        }
    }
    let token_text = &text[start..end];
    let kind = keyword_kind(token_text).unwrap_or(TokenKind::Ident);
    Token {
        kind,
        text: token_text.to_string(),
        range: TextRange::new(start, end),
    }
}

fn keyword_kind(text: &str) -> Option<TokenKind> {
    PUBLIC_KEYWORDS
        .iter()
        .find(|token| token.spelling == text)
        .map(|token| token.kind)
}

fn read_underscore_or_ident(text: &str, start: usize, chars: &mut CharIter<'_>) -> Token {
    let mut end = start + 1;
    let mut has_suffix = false;
    while let Some((index, next)) = chars.peek().copied() {
        if is_ident_continue(next) {
            chars.next();
            end = index + next.len_utf8();
            has_suffix = true;
        } else {
            break;
        }
    }
    Token {
        kind: if has_suffix {
            TokenKind::Hole
        } else {
            TokenKind::Underscore
        },
        text: text[start..end].to_string(),
        range: TextRange::new(start, end),
    }
}

fn read_symbol_token(start: usize, ch: char, chars: &mut CharIter<'_>) -> Token {
    let mut spelling = ch.to_string();
    if let Some((_, next)) = chars.peek().copied() {
        spelling.push(next);
        if let Some(kind) = public_punctuation_kind(&spelling) {
            chars.next();
            if let Some((_, next)) = chars.peek().copied() {
                let mut longer = spelling.clone();
                longer.push(next);
                if let Some(longer_token) = public_punctuation_kind(&longer) {
                    chars.next();
                    return token(longer_token, longer, start, start + 3);
                }
            }
            return token(
                kind,
                spelling,
                start,
                start + ch.len_utf8() + next.len_utf8(),
            );
        }
    }

    let kind = public_punctuation_kind(&ch.to_string()).unwrap_or(TokenKind::Invalid);
    token(kind, ch.to_string(), start, start + ch.len_utf8())
}

fn public_punctuation_kind(text: &str) -> Option<TokenKind> {
    PUBLIC_PUNCTUATION
        .iter()
        .find(|token| token.spelling == text)
        .map(|token| token.kind)
}

fn token(kind: TokenKind, text: impl Into<String>, start: usize, end: usize) -> Token {
    Token {
        kind,
        text: text.into(),
        range: TextRange::new(start, end),
    }
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}
