//! Shared parsing for source numeric literals.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParsedFloatLiteral {
    pub value: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatLiteralError {
    InvalidSyntax,
    Overflow,
    Underflow,
}

/// Converts an unsigned decimal or hexadecimal source Float literal to binary64.
///
/// Rust's decimal conversion performs one correctly rounded conversion to
/// binary64. The source-shape check keeps this boundary narrower than a host
/// floating-point parser, and the exact decimal digits distinguish a written
/// zero from a nonzero value that rounded to zero.
pub fn parse_float_literal(text: &str) -> Result<ParsedFloatLiteral, FloatLiteralError> {
    if text.starts_with("0x") {
        return parse_hex_float_literal(text);
    }

    let source_is_zero = decimal_float_is_zero(text)?;
    if source_is_zero {
        return Ok(ParsedFloatLiteral { value: 0.0 });
    }
    let value = text.parse::<f64>().map_err(|_| decimal_range_error(text))?;
    if value.is_infinite() {
        return Err(FloatLiteralError::Overflow);
    }
    if value == 0.0 && !source_is_zero {
        return Err(FloatLiteralError::Underflow);
    }
    Ok(ParsedFloatLiteral { value })
}

/// Returns whether `index` identifies the sign inside a valid Float exponent.
///
/// Contract consumers use this boundary when they scan source-shaped predicate
/// text for binary `+` and `-` operators.
pub fn float_literal_exponent_sign_at(text: &str, index: usize) -> bool {
    let bytes = text.as_bytes();
    if !matches!(bytes.get(index), Some(b'+' | b'-'))
        || !matches!(
            index.checked_sub(1).and_then(|offset| bytes.get(offset)),
            Some(b'e' | b'E' | b'p' | b'P')
        )
    {
        return false;
    }

    let mut start = index - 1;
    while start > 0 && is_float_candidate_byte(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = index + 1;
    while end < bytes.len() && is_float_candidate_byte(bytes[end]) {
        end += 1;
    }
    parse_float_literal(&text[start..end]).is_ok()
}

fn is_float_candidate_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_')
}

fn decimal_float_is_zero(text: &str) -> Result<bool, FloatLiteralError> {
    let bytes = text.as_bytes();
    let mut cursor = consume_ascii_digits(bytes, 0);
    if cursor == 0 {
        return Err(FloatLiteralError::InvalidSyntax);
    }
    let mut has_point = false;
    let mut significand_end = cursor;
    if bytes.get(cursor) == Some(&b'.') {
        has_point = true;
        cursor += 1;
        let fraction_start = cursor;
        cursor = consume_ascii_digits(bytes, cursor);
        if cursor == fraction_start {
            return Err(FloatLiteralError::InvalidSyntax);
        }
        significand_end = cursor;
    }
    if matches!(bytes.get(cursor), Some(b'e' | b'E')) {
        cursor += 1;
        if matches!(bytes.get(cursor), Some(b'+' | b'-')) {
            cursor += 1;
        }
        let exponent_start = cursor;
        cursor = consume_ascii_digits(bytes, cursor);
        if cursor == exponent_start {
            return Err(FloatLiteralError::InvalidSyntax);
        }
    } else if !has_point {
        return Err(FloatLiteralError::InvalidSyntax);
    }
    if cursor != bytes.len() {
        return Err(FloatLiteralError::InvalidSyntax);
    }
    Ok(bytes[..significand_end]
        .iter()
        .filter(|byte| **byte != b'.')
        .all(|byte| *byte == b'0'))
}

fn decimal_range_error(text: &str) -> FloatLiteralError {
    match text
        .bytes()
        .position(|byte| matches!(byte, b'e' | b'E'))
        .and_then(|index| text.as_bytes().get(index + 1))
    {
        Some(b'-') => FloatLiteralError::Underflow,
        _ => FloatLiteralError::Overflow,
    }
}

struct HexFloatSyntax<'a> {
    whole_digits: &'a [u8],
    fraction_digits: &'a [u8],
    exponent: &'a str,
}

struct HexFloatMagnitude {
    nibbles: Vec<u8>,
    binary_exponent: i128,
    bit_length: i128,
}

fn parse_hex_float_literal(text: &str) -> Result<ParsedFloatLiteral, FloatLiteralError> {
    let syntax = scan_hex_float_syntax(text)?;
    let Some(magnitude) = normalize_hex_float(syntax) else {
        return Ok(ParsedFloatLiteral { value: 0.0 });
    };
    let bits = encode_hex_float(&magnitude)?;
    Ok(ParsedFloatLiteral {
        value: f64::from_bits(bits),
    })
}

fn scan_hex_float_syntax(text: &str) -> Result<HexFloatSyntax<'_>, FloatLiteralError> {
    let bytes = text.as_bytes();
    let mut cursor = 2;
    let whole_start = cursor;
    cursor = consume_hex_digits(bytes, cursor);
    let whole_end = cursor;
    let mut fraction_start = cursor;
    let mut fraction_end = cursor;
    if bytes.get(cursor) == Some(&b'.') {
        cursor += 1;
        fraction_start = cursor;
        cursor = consume_hex_digits(bytes, cursor);
        fraction_end = cursor;
    }
    if whole_end == whole_start && fraction_end == fraction_start {
        return Err(FloatLiteralError::InvalidSyntax);
    }
    if !matches!(bytes.get(cursor), Some(b'p' | b'P')) {
        return Err(FloatLiteralError::InvalidSyntax);
    }
    cursor += 1;
    let exponent_start = cursor;
    if matches!(bytes.get(cursor), Some(b'+' | b'-')) {
        cursor += 1;
    }
    let exponent_digits = cursor;
    cursor = consume_ascii_digits(bytes, cursor);
    if cursor == exponent_digits || cursor != bytes.len() {
        return Err(FloatLiteralError::InvalidSyntax);
    }

    Ok(HexFloatSyntax {
        whole_digits: &bytes[whole_start..whole_end],
        fraction_digits: &bytes[fraction_start..fraction_end],
        exponent: &text[exponent_start..],
    })
}

fn normalize_hex_float(syntax: HexFloatSyntax<'_>) -> Option<HexFloatMagnitude> {
    let nibbles = syntax
        .whole_digits
        .iter()
        .chain(syntax.fraction_digits)
        .map(|byte| hex_value(*byte).expect("validated hexadecimal digit"))
        .skip_while(|nibble| *nibble == 0)
        .collect::<Vec<_>>();
    if nibbles.is_empty() {
        return None;
    }

    let written_exponent = parse_clamped_exponent(syntax.exponent);
    let binary_exponent = written_exponent.saturating_sub(
        i128::try_from(syntax.fraction_digits.len())
            .unwrap_or(i128::MAX)
            .saturating_mul(4),
    );
    let leading_bits = i128::from(u8::BITS - nibbles[0].leading_zeros());
    let bit_length = leading_bits.saturating_add(
        i128::try_from(nibbles.len() - 1)
            .unwrap_or(i128::MAX)
            .saturating_mul(4),
    );
    Some(HexFloatMagnitude {
        nibbles,
        binary_exponent,
        bit_length,
    })
}

fn encode_hex_float(magnitude: &HexFloatMagnitude) -> Result<u64, FloatLiteralError> {
    let top_exponent = magnitude
        .bit_length
        .saturating_sub(1)
        .saturating_add(magnitude.binary_exponent);
    if top_exponent >= -1022 {
        encode_normal_hex_float(magnitude, top_exponent)
    } else {
        encode_subnormal_hex_float(magnitude)
    }
}

fn encode_normal_hex_float(
    magnitude: &HexFloatMagnitude,
    mut top_exponent: i128,
) -> Result<u64, FloatLiteralError> {
    if top_exponent > 1023 {
        return Err(FloatLiteralError::Overflow);
    }
    let shift = magnitude.bit_length.saturating_sub(53);
    let mut significand = round_hex_integer(&magnitude.nibbles, magnitude.bit_length, shift);
    if significand == (1_u64 << 53) {
        significand >>= 1;
        top_exponent += 1;
        if top_exponent > 1023 {
            return Err(FloatLiteralError::Overflow);
        }
    }
    Ok((((top_exponent + 1023) as u64) << 52) | (significand - (1_u64 << 52)))
}

fn encode_subnormal_hex_float(magnitude: &HexFloatMagnitude) -> Result<u64, FloatLiteralError> {
    let shift = magnitude
        .binary_exponent
        .saturating_add(1074)
        .saturating_neg();
    let significand = round_hex_integer(&magnitude.nibbles, magnitude.bit_length, shift);
    if significand == 0 {
        Err(FloatLiteralError::Underflow)
    } else {
        Ok(significand)
    }
}

fn consume_ascii_digits(bytes: &[u8], mut cursor: usize) -> usize {
    while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
        cursor += 1;
    }
    cursor
}

fn consume_hex_digits(bytes: &[u8], mut cursor: usize) -> usize {
    while bytes.get(cursor).copied().and_then(hex_value).is_some() {
        cursor += 1;
    }
    cursor
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn parse_clamped_exponent(text: &str) -> i128 {
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'+') => (false, &text[1..]),
        Some(b'-') => (true, &text[1..]),
        _ => (false, text),
    };
    let magnitude = digits.bytes().fold(0_i128, |value, digit| {
        value
            .saturating_mul(10)
            .saturating_add(i128::from(digit - b'0'))
    });
    if negative {
        magnitude.saturating_neg()
    } else {
        magnitude
    }
}

fn round_hex_integer(nibbles: &[u8], bit_length: i128, shift: i128) -> u64 {
    if shift <= 0 {
        let value = nibbles
            .iter()
            .fold(0_u64, |value, nibble| (value << 4) | u64::from(*nibble));
        return value << u32::try_from(shift.saturating_neg()).unwrap_or(u32::MAX);
    }
    if shift > bit_length {
        return 0;
    }

    let kept_bits = bit_length.saturating_sub(shift).max(0);
    let mut kept = 0_u64;
    let mut significant_index = 0_i128;
    let mut guard = false;
    let mut sticky = false;
    let first_significant_bits = u8::BITS - nibbles[0].leading_zeros();
    for (nibble_index, nibble) in nibbles.iter().enumerate() {
        for bit_index in (0..4).rev() {
            if nibble_index == 0 && bit_index >= first_significant_bits {
                continue;
            }
            let set = (*nibble & (1 << bit_index)) != 0;
            if significant_index < kept_bits {
                kept = (kept << 1) | u64::from(set);
            } else if significant_index == kept_bits {
                guard = set;
            } else {
                sticky |= set;
            }
            significant_index += 1;
        }
    }
    if guard && (sticky || kept & 1 == 1) {
        kept + 1
    } else {
        kept
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegerRadix {
    Decimal,
    Binary,
    Hexadecimal,
}

impl IntegerRadix {
    pub fn base(self) -> u32 {
        match self {
            Self::Decimal => 10,
            Self::Binary => 2,
            Self::Hexadecimal => 16,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Decimal => "decimal",
            Self::Binary => "binary",
            Self::Hexadecimal => "hexadecimal",
        }
    }

    pub fn accepted_digits(self) -> &'static str {
        match self {
            Self::Decimal => "0 through 9",
            Self::Binary => "0 or 1",
            Self::Hexadecimal => "0 through 9, a through f, or A through F",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedIntegerLiteral {
    pub value: i64,
    pub radix: IntegerRadix,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegerLiteralError {
    MissingDigits {
        radix: IntegerRadix,
    },
    UnsupportedUppercasePrefix {
        radix: IntegerRadix,
    },
    InvalidDigit {
        radix: IntegerRadix,
        byte_offset: usize,
        character: char,
    },
    Separator {
        radix: IntegerRadix,
        byte_offset: usize,
    },
    PrefixedFloat {
        radix: IntegerRadix,
        byte_offset: usize,
    },
    OutOfRange {
        radix: IntegerRadix,
    },
}

pub fn parse_integer_literal(text: &str) -> Result<ParsedIntegerLiteral, IntegerLiteralError> {
    let (radix, digits) = if let Some(digits) = text.strip_prefix("0b") {
        (IntegerRadix::Binary, digits)
    } else if let Some(digits) = text.strip_prefix("0x") {
        (IntegerRadix::Hexadecimal, digits)
    } else if text.starts_with("0B") {
        return Err(IntegerLiteralError::UnsupportedUppercasePrefix {
            radix: IntegerRadix::Binary,
        });
    } else if text.starts_with("0X") {
        return Err(IntegerLiteralError::UnsupportedUppercasePrefix {
            radix: IntegerRadix::Hexadecimal,
        });
    } else {
        (IntegerRadix::Decimal, text)
    };

    if digits.is_empty() {
        return Err(IntegerLiteralError::MissingDigits { radix });
    }

    let prefix_len = text.len() - digits.len();
    for (offset, character) in digits.char_indices() {
        let byte_offset = prefix_len + offset;
        if character == '_' {
            return Err(IntegerLiteralError::Separator { radix, byte_offset });
        }
        if character == '.' && radix != IntegerRadix::Decimal {
            return Err(IntegerLiteralError::PrefixedFloat { radix, byte_offset });
        }
        if character.to_digit(radix.base()).is_none() {
            return Err(IntegerLiteralError::InvalidDigit {
                radix,
                byte_offset,
                character,
            });
        }
    }

    i64::from_str_radix(digits, radix.base())
        .map(|value| ParsedIntegerLiteral { value, radix })
        .map_err(|_| IntegerLiteralError::OutOfRange { radix })
}

#[cfg(test)]
mod tests {
    use super::{
        FloatLiteralError, IntegerLiteralError, IntegerRadix, float_literal_exponent_sign_at,
        parse_float_literal, parse_integer_literal,
    };

    fn decimal_fraction(zeros: usize, digits: &str) -> String {
        format!("0.{}{digits}", "0".repeat(zeros))
    }

    fn decimal_power(base: u8, exponent: usize) -> String {
        let mut digits = vec![1u8];
        for _ in 0..exponent {
            let mut carry = 0u16;
            for digit in &mut digits {
                let product = u16::from(*digit) * u16::from(base) + carry;
                *digit = (product % 10) as u8;
                carry = product / 10;
            }
            while carry != 0 {
                digits.push((carry % 10) as u8);
                carry /= 10;
            }
        }
        digits
            .into_iter()
            .rev()
            .map(|digit| char::from(b'0' + digit))
            .collect()
    }

    fn adjust_last_decimal_digit(text: &str, delta: i8) -> String {
        let mut bytes = text.as_bytes().to_vec();
        let last = bytes.last_mut().expect("decimal digit");
        *last = ((*last - b'0') as i8 + delta) as u8 + b'0';
        String::from_utf8(bytes).expect("decimal ASCII")
    }

    #[test]
    fn rounds_decimal_values_once_to_binary64_ties_to_even() {
        let cases = [
            ("9007199254740993.0", 0x4340_0000_0000_0000),
            ("9007199254740995.0", 0x4340_0000_0000_0002),
            ("1.5", 0x3ff8_0000_0000_0000),
        ];
        for (text, expected_bits) in cases {
            assert_eq!(
                parse_float_literal(text).unwrap().value.to_bits(),
                expected_bits
            );
        }
    }

    #[test]
    fn applies_subnormal_and_zero_range_boundaries() {
        let rounds_to_min_subnormal = decimal_fraction(323, "4");
        let rounds_to_zero = decimal_fraction(323, "2");
        assert_eq!(
            parse_float_literal(&rounds_to_min_subnormal)
                .unwrap()
                .value
                .to_bits(),
            1
        );
        assert_eq!(
            parse_float_literal(&rounds_to_zero),
            Err(FloatLiteralError::Underflow)
        );
        assert_eq!(parse_float_literal("0.0").unwrap().value.to_bits(), 0);
    }

    #[test]
    fn rounds_the_exact_zero_to_subnormal_midpoint_ties_to_even() {
        let numerator = decimal_power(5, 1075);
        let midpoint = decimal_fraction(1075 - numerator.len(), &numerator);
        let below = adjust_last_decimal_digit(&midpoint, -1);
        let above = adjust_last_decimal_digit(&midpoint, 1);

        assert_eq!(
            parse_float_literal(&below),
            Err(FloatLiteralError::Underflow)
        );
        assert_eq!(
            parse_float_literal(&midpoint),
            Err(FloatLiteralError::Underflow)
        );
        assert_eq!(parse_float_literal(&above).unwrap().value.to_bits(), 1);
    }

    #[test]
    fn rejects_overflow_and_non_literal_host_spellings() {
        let overflow = format!("1{}.0", "0".repeat(309));
        assert_eq!(
            parse_float_literal(&overflow),
            Err(FloatLiteralError::Overflow)
        );
        for text in ["1", "1.", ".5", "1e", "-0.0", "NaN", "inf"] {
            assert_eq!(
                parse_float_literal(text),
                Err(FloatLiteralError::InvalidSyntax)
            );
        }
    }

    #[test]
    fn parses_decimal_exponents_and_preserves_zero_with_enormous_exponents() {
        let cases = [
            ("1e3", 1000.0_f64.to_bits()),
            ("1E+3", 1000.0_f64.to_bits()),
            ("1.25e2", 125.0_f64.to_bits()),
            ("9007199254740993e0", 0x4340_0000_0000_0000),
            ("5e-324", 1),
            ("0e9999999999999999999999999", 0),
            ("0.0e-9999999999999999999999999", 0),
        ];
        for (text, expected_bits) in cases {
            assert_eq!(
                parse_float_literal(text).unwrap().value.to_bits(),
                expected_bits,
                "{text}"
            );
        }
        assert_eq!(
            parse_float_literal("1e309"),
            Err(FloatLiteralError::Overflow)
        );
        assert_eq!(
            parse_float_literal("1e-400"),
            Err(FloatLiteralError::Underflow)
        );
    }

    #[test]
    fn parses_hexadecimal_exponents_with_binary64_rounding() {
        let cases = [
            ("0x1.8p+1", 3.0_f64.to_bits()),
            ("0x.8P1", 1.0_f64.to_bits()),
            ("0x1.p0", 1.0_f64.to_bits()),
            ("0x1p-1074", 1),
            ("0x1p-1022", 0x0010_0000_0000_0000),
            ("0x1p-52", 0x3cb0_0000_0000_0000),
            ("0x1.fffffffffffffp1023", 0x7fef_ffff_ffff_ffff),
            ("0x1.00000000000008p0", 0x3ff0_0000_0000_0000),
            ("0x1.00000000000018p0", 0x3ff0_0000_0000_0002),
            ("0x1.8p-1075", 1),
            ("0x0p0", 0),
        ];
        for (text, expected_bits) in cases {
            assert_eq!(
                parse_float_literal(text).unwrap().value.to_bits(),
                expected_bits,
                "{text}"
            );
        }
        assert_eq!(
            parse_float_literal("0x1p1024"),
            Err(FloatLiteralError::Overflow)
        );
        assert_eq!(
            parse_float_literal("0x1p-1075"),
            Err(FloatLiteralError::Underflow)
        );
        assert_eq!(
            parse_float_literal("0x3p-9999999999999999999999999"),
            Err(FloatLiteralError::Underflow)
        );
    }

    #[test]
    fn preserves_hexadecimal_rounding_and_syntax_boundaries() {
        let cases = [
            ("0x1.fffffffffffff7p1023", 0x7fef_ffff_ffff_ffff),
            ("0x1.fffffffffffff8p0", 2.0_f64.to_bits()),
        ];
        for (text, expected_bits) in cases {
            assert_eq!(
                parse_float_literal(text).unwrap().value.to_bits(),
                expected_bits,
                "{text}"
            );
        }
        assert_eq!(
            parse_float_literal("0x1.fffffffffffff8p1023"),
            Err(FloatLiteralError::Overflow)
        );
        for text in ["0xp0", "0x.p0", "0x1", "0x1p", "0x1p+", "0x1p0x"] {
            assert_eq!(
                parse_float_literal(text),
                Err(FloatLiteralError::InvalidSyntax),
                "{text}"
            );
        }
    }

    #[test]
    fn identifies_exponent_signs_without_hiding_binary_operators() {
        for (text, index) in [
            ("value + 1e-3", 10),
            ("value + 0x1p+2", 12),
            ("-1.25E+4", 6),
        ] {
            assert!(float_literal_exponent_sign_at(text, index), "{text}");
        }
        for (text, index) in [("value + 1", 6), ("cap+1", 3), ("1e+ + 2", 2)] {
            assert!(!float_literal_exponent_sign_at(text, index), "{text}");
        }
    }

    #[test]
    fn parses_equivalent_radix_spellings() {
        for text in ["10", "0b1010", "0x0a", "0x0A"] {
            assert_eq!(parse_integer_literal(text).unwrap().value, 10);
        }
    }

    #[test]
    fn rejects_the_first_invalid_digit() {
        assert_eq!(
            parse_integer_literal("0b102"),
            Err(IntegerLiteralError::InvalidDigit {
                radix: IntegerRadix::Binary,
                byte_offset: 4,
                character: '2',
            })
        );
    }

    #[test]
    fn applies_the_signed_int_literal_limit_to_every_radix() {
        for text in [
            "9223372036854775807",
            "0b111111111111111111111111111111111111111111111111111111111111111",
            "0x7FFFFFFFFFFFFFFF",
        ] {
            assert_eq!(parse_integer_literal(text).unwrap().value, i64::MAX);
        }
        for text in [
            "9223372036854775808",
            "0b1000000000000000000000000000000000000000000000000000000000000000",
            "0x8000000000000000",
        ] {
            assert!(matches!(
                parse_integer_literal(text),
                Err(IntegerLiteralError::OutOfRange { .. })
            ));
        }
    }
}
