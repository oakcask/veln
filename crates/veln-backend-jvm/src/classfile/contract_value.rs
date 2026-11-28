use super::*;

pub(super) enum ContractValue<'a> {
    Not(&'a str),
    Negate(&'a str),
    Binary {
        left: &'a str,
        right: &'a str,
        op: BinaryOp,
    },
    BitwiseNot(&'a str),
    Call {
        callee: &'a str,
        args: Vec<&'a str>,
    },
    Field {
        base: &'a str,
        field: &'a str,
    },
    Scalar(ContractScalar<'a>),
}

pub(super) enum ContractScalar<'a> {
    Bool(bool),
    Unit,
    String(&'a str),
    Integer(i64),
    Float(f64),
    Symbol(&'a str),
}

pub(super) fn parse_contract_value<'a>(text: &'a str, contract: &IrContract) -> ContractValue<'a> {
    let text = strip_contract_outer_parens(text.trim());
    if let Some(binary) = parse_contract_binary_value(text) {
        return binary;
    }
    if let Some(prefix) = parse_contract_prefix_value(text, contract) {
        return prefix;
    }
    parse_contract_atomic_value(text, contract)
}

fn parse_contract_binary_value(text: &str) -> Option<ContractValue<'_>> {
    for operators in contract_binary_operator_groups() {
        if let Some((left, right, op)) = split_contract_binary_group(text, operators) {
            return Some(ContractValue::Binary { left, right, op });
        }
    }
    None
}

fn parse_contract_prefix_value<'a>(
    text: &'a str,
    contract: &IrContract,
) -> Option<ContractValue<'a>> {
    if let Some(rest) = text.strip_prefix("not")
        && (rest.starts_with(' ') || rest.starts_with('('))
    {
        return Some(ContractValue::Not(rest.trim_start()));
    }
    if let Some(rest) = text.strip_prefix('-')
        && contract_integer_value(text).is_none()
        && contract_float_value(text, contract).is_none()
    {
        return Some(ContractValue::Negate(rest));
    }
    text.strip_prefix('~').map(ContractValue::BitwiseNot)
}

fn parse_contract_atomic_value<'a>(text: &'a str, contract: &IrContract) -> ContractValue<'a> {
    if let Some((callee, args)) = parse_contract_call(text) {
        return ContractValue::Call { callee, args };
    }
    if text.starts_with('"') && text.ends_with('"') {
        return ContractValue::Scalar(ContractScalar::String(text));
    }
    if let Some(value) = parse_contract_numeric_scalar(text, contract) {
        return ContractValue::Scalar(value);
    }
    if let Some((base, field)) = text.split_once('.') {
        return ContractValue::Field { base, field };
    }
    match text {
        "true" => ContractValue::Scalar(ContractScalar::Bool(true)),
        "false" => ContractValue::Scalar(ContractScalar::Bool(false)),
        "()" => ContractValue::Scalar(ContractScalar::Unit),
        _ if text.starts_with('"') && text.ends_with('"') => {
            ContractValue::Scalar(ContractScalar::String(text))
        }
        _ => ContractValue::Scalar(parse_contract_scalar(text, contract)),
    }
}

fn contract_binary_operator_groups() -> &'static [&'static [(&'static str, BinaryOp)]] {
    &[
        &[("or", BinaryOp::Or)],
        &[("and", BinaryOp::And)],
        &[("|", BinaryOp::BitwiseOr)],
        &[("^", BinaryOp::BitwiseXor)],
        &[("&", BinaryOp::BitwiseAnd)],
        &[("==", BinaryOp::Equal), ("!=", BinaryOp::NotEqual)],
        &[
            (">=", BinaryOp::GreaterEqual),
            ("<=", BinaryOp::LessEqual),
            (">", BinaryOp::Greater),
            ("<", BinaryOp::Less),
        ],
        &[
            (">>>", BinaryOp::ShiftRightLogical),
            (">>", BinaryOp::ShiftRight),
            ("<<", BinaryOp::ShiftLeft),
        ],
        &[("+", BinaryOp::Add), ("-", BinaryOp::Subtract)],
        &[
            ("*", BinaryOp::Multiply),
            ("/", BinaryOp::Divide),
            ("%", BinaryOp::Remainder),
        ],
    ]
}

fn split_contract_binary_group<'a>(
    text: &'a str,
    operators: &[(&'static str, BinaryOp)],
) -> Option<(&'a str, &'a str, BinaryOp)> {
    operators
        .iter()
        .filter_map(|(operator, op)| {
            split_contract_binary(text, operator).map(|(left, right)| (left, right, *op))
        })
        .max_by_key(|(left, _, _)| left.len())
}

fn parse_contract_scalar<'a>(text: &'a str, contract: &IrContract) -> ContractScalar<'a> {
    parse_contract_numeric_scalar(text, contract).unwrap_or(ContractScalar::Symbol(text))
}

fn parse_contract_numeric_scalar<'a>(
    text: &'a str,
    contract: &IrContract,
) -> Option<ContractScalar<'a>> {
    contract_integer_value(text)
        .map(ContractScalar::Integer)
        .or_else(|| contract_float_value(text, contract).map(ContractScalar::Float))
}

fn contract_float_value(text: &str, contract: &IrContract) -> Option<f64> {
    if let Some(magnitude) = text.strip_prefix('-') {
        return contract_float_value(magnitude.trim(), contract).map(|value| -value);
    }
    contract
        .float_literals
        .get(text)
        .copied()
        .map(f64::from_bits)
}

fn contract_integer_value(text: &str) -> Option<i64> {
    if let Some(magnitude) = text.strip_prefix('-') {
        return parse_integer_literal(magnitude.trim())
            .ok()
            .and_then(|literal| literal.value.checked_neg());
    }
    parse_integer_literal(text)
        .ok()
        .map(|literal| literal.value)
}

pub(crate) fn split_contract_binary<'a>(text: &'a str, op: &str) -> Option<(&'a str, &'a str)> {
    let bytes = text.as_bytes();
    let mut split = None;
    for_each_contract_top_level_character(text, |index, _| {
        if index + op.len() <= text.len() && contract_operator_at(bytes, index, op.as_bytes()) {
            let left = text[..index].trim();
            let right = text[index + op.len()..].trim();
            if !left.is_empty() && !right.is_empty() {
                split = Some((left, right));
            }
        }
    });
    split
}

fn for_each_contract_top_level_character(text: &str, mut visit: impl FnMut(usize, char)) {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => in_string = true,
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => visit(index, character),
            _ => {}
        }
    }
}

fn contract_operator_at(text: &[u8], index: usize, operator: &[u8]) -> bool {
    if !text[index..].starts_with(operator) {
        return false;
    }
    if matches!(operator, b"+" | b"-")
        && veln_literals::float_literal_exponent_sign_at(
            std::str::from_utf8(text).expect("contract text is valid UTF-8"),
            index,
        )
    {
        return false;
    }
    let previous = index
        .checked_sub(1)
        .and_then(|index| text.get(index))
        .copied();
    let next = text.get(index + operator.len()).copied();
    match operator {
        b"-" => text[..index]
            .iter()
            .rev()
            .find(|byte| !byte.is_ascii_whitespace())
            .is_some_and(|byte| {
                !matches!(
                    byte,
                    b'(' | b'+'
                        | b'-'
                        | b'*'
                        | b'/'
                        | b'%'
                        | b'<'
                        | b'>'
                        | b'='
                        | b'!'
                        | b'&'
                        | b'|'
                        | b'^'
                )
            }),
        b"and" | b"or" => {
            !previous.is_some_and(is_contract_identifier_byte)
                && !next.is_some_and(is_contract_identifier_byte)
        }
        b">" => previous != Some(b'>') && !matches!(next, Some(b'>' | b'=')),
        b">>" | b">>>" => previous != Some(b'>') && next != Some(b'>'),
        b"<" => previous != Some(b'<') && !matches!(next, Some(b'<' | b'=')),
        b"<<" => previous != Some(b'<') && next != Some(b'<'),
        b"|" => next != Some(b'>'),
        _ => true,
    }
}

fn is_contract_identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

pub(super) fn strip_contract_outer_parens(mut text: &str) -> &str {
    loop {
        let Some(inner) = text
            .strip_prefix('(')
            .and_then(|text| text.strip_suffix(')'))
        else {
            return text;
        };
        let mut depth = 0usize;
        let mut closes_at_end = false;
        let mut in_string = false;
        let mut escaped = false;
        for (index, ch) in text.char_indices() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            match ch {
                '"' => in_string = true,
                '(' => depth += 1,
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        closes_at_end = index + ch.len_utf8() == text.len();
                        if !closes_at_end {
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        if !closes_at_end {
            return text;
        }
        text = inner.trim();
    }
}

fn parse_contract_call(text: &str) -> Option<(&str, Vec<&str>)> {
    let open = text.find('(')?;
    if !text.ends_with(')') {
        return None;
    }
    let callee = text[..open].trim();
    if callee.is_empty()
        || !callee
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == ':')
    {
        return None;
    }
    let inner = &text[open + 1..text.len() - 1];
    Some((callee, split_contract_args(inner)))
}

fn split_contract_args(text: &str) -> Vec<&str> {
    let mut args = Vec::new();
    let mut start = 0usize;
    for_each_contract_top_level_character(text, |index, character| {
        if character == ',' {
            let arg = text[start..index].trim();
            if !arg.is_empty() {
                args.push(arg);
            }
            start = index + 1;
        }
    });
    let arg = text[start..].trim();
    if !arg.is_empty() {
        args.push(arg);
    }
    args
}
