use super::*;

pub(crate) fn contract_calls(predicate: &str) -> Vec<ContractCall> {
    let bytes = predicate.as_bytes();
    let mut calls = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'"' {
            index = string_literal_end(predicate, index).unwrap_or(predicate.len());
            continue;
        }
        if bytes[index] != b'('
            || index == 0
            || !predicate[..index].trim_end().ends_with_identifier()
        {
            index += 1;
            continue;
        }
        let Some(callee_start) = callee_start(predicate, index) else {
            index += 1;
            continue;
        };
        let Some(close) = matching_close(predicate, index) else {
            index += 1;
            continue;
        };
        let (args, arg_ranges) = split_call_args(&predicate[index + 1..close], index + 1);
        calls.push(ContractCall {
            callee: predicate[callee_start..index].trim().to_string(),
            args,
            arg_ranges,
            start: callee_start,
            end: close + 1,
        });
        index += 1;
    }
    calls
}

pub(super) trait EndsWithIdentifier {
    fn ends_with_identifier(&self) -> bool;
}

impl EndsWithIdentifier for str {
    fn ends_with_identifier(&self) -> bool {
        self.chars()
            .next_back()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    }
}

pub(super) fn callee_start(predicate: &str, open: usize) -> Option<usize> {
    let bytes = predicate.as_bytes();
    let mut index = open;
    while index > 0 {
        let ch = bytes[index - 1] as char;
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == ':' {
            index -= 1;
        } else {
            break;
        }
    }
    (index < open).then_some(index)
}

pub(super) fn matching_close(predicate: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut string_scanner = StringLiteralScanner::default();
    for (relative_index, ch) in predicate[open..].char_indices() {
        if string_scanner.consume(ch) {
            continue;
        }
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open + relative_index);
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn split_call_args(text: &str, offset: usize) -> (Vec<String>, Vec<Range<usize>>) {
    let mut args = Vec::new();
    let mut ranges = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut string_scanner = StringLiteralScanner::default();
    for (index, ch) in text.char_indices() {
        if string_scanner.consume(ch) {
            continue;
        }
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                push_call_arg(text, offset, start, index, &mut args, &mut ranges);
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    push_call_arg(text, offset, start, text.len(), &mut args, &mut ranges);
    (args, ranges)
}

fn push_call_arg(
    text: &str,
    offset: usize,
    start: usize,
    end: usize,
    args: &mut Vec<String>,
    ranges: &mut Vec<Range<usize>>,
) {
    let untrimmed = &text[start..end];
    let arg = untrimmed.trim();
    if !arg.is_empty() {
        args.push(arg.to_string());
        let leading = untrimmed.len() - untrimmed.trim_start().len();
        let arg_start = offset + start + leading;
        ranges.push(arg_start..arg_start + arg.len());
    }
}

pub(crate) fn referenced_names(predicate: &str) -> Vec<String> {
    let mut names = Vec::new();
    let bytes = predicate.as_bytes();
    let skipped_tokens = lex(&SourceFile::new("<contract-predicate>", predicate))
        .tokens
        .into_iter()
        .filter(|token| {
            matches!(
                token.kind,
                TokenKind::String | TokenKind::Int | TokenKind::Float | TokenKind::MalformedInt
            )
        })
        .map(|token| (token.range.start, token.range.end))
        .collect::<HashMap<_, _>>();
    let mut index = 0usize;
    while index < bytes.len() {
        if let Some(end) = skipped_tokens.get(&index) {
            index = *end;
            continue;
        }
        let ch = bytes[index] as char;
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = index;
            index += 1;
            while index < bytes.len() {
                let ch = bytes[index] as char;
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    index += 1;
                } else {
                    break;
                }
            }
            if start >= 2 && &predicate[start - 2..start] == "::" {
                continue;
            }
            if index + 2 <= bytes.len() && &predicate[index..index + 2] == "::" {
                continue;
            }
            if start >= 1 && &predicate[start - 1..start] == "." {
                continue;
            }
            let name = predicate[start..index].to_string();
            if !names.contains(&name) {
                names.push(name);
            }
        } else {
            index += 1;
        }
    }
    names
}

pub(crate) fn is_contract_keyword(name: &str) -> bool {
    matches!(name, "and" | "or" | "not")
}

// Collect paths from lexical tokens, not argument spellings: grouping is not
// part of declaration identity, and literal contents and field names are not
// references to top-level functions. Contracts have no local binding forms;
// the caller supplies their parameter/result scope when resolving these paths.
pub(crate) fn referenced_name_paths(predicate: &str) -> Vec<Vec<String>> {
    let tokens = lex(&SourceFile::new("<contract-predicate>", predicate))
        .tokens
        .into_iter()
        .filter(|token| {
            !matches!(
                token.kind,
                TokenKind::Whitespace | TokenKind::Comment | TokenKind::Newline
            )
        })
        .collect::<Vec<_>>();
    let mut paths = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if !tokens[index].kind.is_bare_expression_identifier() {
            index += 1;
            continue;
        }
        let start = index;
        let mut segments =
            vec![predicate[tokens[index].range.start..tokens[index].range.end].to_string()];
        index += 1;
        while index + 1 < tokens.len()
            && tokens[index].kind == TokenKind::DoubleColon
            && tokens[index + 1].kind.is_contextual_identifier()
        {
            let range = tokens[index + 1].range;
            segments.push(predicate[range.start..range.end].to_string());
            index += 2;
        }
        if start == 0
            || !matches!(
                tokens[start - 1].kind,
                TokenKind::Dot | TokenKind::DoubleColon
            )
        {
            paths.push(segments);
        }
    }
    paths
}
