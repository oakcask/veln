use super::*;

pub(super) fn reserved_bits_primitive(
    ty: &str,
) -> Option<Result<(i64, i64), ReservedBitsArgumentReason>> {
    let rest = ty.strip_prefix("ReservedBits")?;
    if starts_as_longer_identifier(rest) {
        return None;
    }
    reserved_bits_arguments(rest.trim()).map(|result| {
        result.and_then(|args| {
            parse_reserved_bits_pair(args[0], args[1])
                .map_err(|()| ReservedBitsArgumentReason::Literal)
        })
    })
}

fn starts_as_longer_identifier(text: &str) -> bool {
    text.chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn reserved_bits_arguments(text: &str) -> Option<Result<Vec<&str>, ReservedBitsArgumentReason>> {
    if text.is_empty() {
        return Some(Err(ReservedBitsArgumentReason::Arity));
    }
    if !text.starts_with('(') {
        return None;
    }
    if !text.ends_with(')') {
        return Some(Err(ReservedBitsArgumentReason::Arity));
    }
    let args = text[1..text.len() - 1]
        .trim()
        .split(',')
        .map(str::trim)
        .filter(|arg| !arg.is_empty())
        .collect::<Vec<_>>();
    if args.len() == 2 {
        Some(Ok(args))
    } else {
        Some(Err(ReservedBitsArgumentReason::Arity))
    }
}

fn parse_reserved_bits_pair(width: &str, value: &str) -> Result<(i64, i64), ()> {
    Ok((
        parse_reserved_bits_integer(width)?,
        parse_reserved_bits_integer(value)?,
    ))
}

pub(super) fn parse_reserved_bits_integer(text: &str) -> Result<i64, ()> {
    parse_integer_literal(text)
        .map(|literal| literal.value)
        .map_err(|_| ())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReservedBitsArgumentReason {
    Arity,
    Literal,
}

pub(super) fn reserved_bits_format_diagnostic(
    schema: &SchemaDecl,
    field: &SchemaField,
) -> Diagnostic {
    Diagnostic::new(
        "schema.reserved_bits_primitive",
        Severity::Error,
        DiagnosticKind::Type,
        "`ReservedBits` can only be used in a `format binary` schema field",
        Some(field.span.clone()),
        reserved_bits_field_details(schema, field, "non_binary_format"),
    )
}

pub(super) fn reserved_bits_argument_diagnostic(
    schema: &SchemaDecl,
    field: &SchemaField,
    reason: ReservedBitsArgumentReason,
) -> Diagnostic {
    let reason_text = match reason {
        ReservedBitsArgumentReason::Arity => "argument_count",
        ReservedBitsArgumentReason::Literal => "non_literal_argument",
    };
    let message = match reason {
        ReservedBitsArgumentReason::Arity => {
            "`ReservedBits` requires width and value integer arguments"
        }
        ReservedBitsArgumentReason::Literal => {
            "`ReservedBits` arguments must be literal non-negative integers"
        }
    };
    Diagnostic::new(
        "schema.reserved_bits_primitive",
        Severity::Error,
        DiagnosticKind::Type,
        message,
        Some(field.span.clone()),
        reserved_bits_field_details(schema, field, reason_text),
    )
}

fn reserved_bits_field_details(
    schema: &SchemaDecl,
    field: &SchemaField,
    reason: &'static str,
) -> JsonValue {
    JsonValue::object([
        ("phase", JsonValue::string("schema")),
        (
            "node_id",
            JsonValue::string(field.node_id.display("schema-field")),
        ),
        (
            "schema",
            JsonValue::string(schema.name.as_deref().unwrap_or("<missing>")),
        ),
        ("field", JsonValue::string(field.name.clone())),
        ("primitive", JsonValue::string("ReservedBits")),
        ("reason", JsonValue::string(reason)),
    ])
}

pub(super) fn reserved_bits_encode_shape_diagnostic(
    schema: &SchemaDecl,
    field: &SchemaField,
    field_index: Option<usize>,
    reserved: (i64, i64),
) -> Diagnostic {
    let layout = reserved_bits_unsupported_layout_context(schema, field_index, reserved.0);
    let mut details = vec![
        (
            "schema",
            JsonValue::string(schema.name.clone().unwrap_or_default()),
        ),
        ("field", JsonValue::string(field.name.clone())),
        ("primitive", JsonValue::string("ReservedBits")),
        ("bit_width", JsonValue::Number(reserved.0)),
        ("expected_value", JsonValue::Number(reserved.1)),
        ("reason", JsonValue::string("unsupported_encode_shape")),
        (
            "supported_layout_family",
            JsonValue::string(layout.supported_layout_family),
        ),
    ];
    if let Some(previous_width) = layout.previous_visible_bit_width {
        details.push((
            "previous_visible_bit_width",
            JsonValue::Number(i64::from(previous_width)),
        ));
    }
    if let Some(next_width) = layout.next_visible_bit_width {
        details.push((
            "next_visible_bit_width",
            JsonValue::Number(i64::from(next_width)),
        ));
    }

    let mut diagnostic = Diagnostic::new(
        "schema.reserved_bits_encode",
        Severity::Error,
        DiagnosticKind::Type,
        format!(
            "`ReservedBits({}, {})` is outside the supported binary schema field layouts",
            reserved.0, reserved.1
        ),
        Some(field.span.clone()),
        JsonValue::object(details),
    );
    diagnostic.related.push(JsonValue::object([(
        "message",
        JsonValue::string(format!(
            "Schema `{}` field `{}` declares ReservedBits({}, {}).",
            schema.name.clone().unwrap_or_default(),
            field.name,
            reserved.0,
            reserved.1
        )),
    )]));
    diagnostic.related.push(JsonValue::object([(
        "message",
        JsonValue::string(layout.human_adjacent_note),
    )]));
    diagnostic.related.push(JsonValue::object([(
        "message",
        JsonValue::string(format!(
            "Supported layout family: {}; {}",
            layout.supported_layout_family, layout.human_supported_note
        )),
    )]));
    diagnostic
}

pub(super) struct ReservedBitsUnsupportedLayoutContext {
    pub(super) supported_layout_family: &'static str,
    pub(super) previous_visible_bit_width: Option<u8>,
    pub(super) next_visible_bit_width: Option<u8>,
    pub(super) human_adjacent_note: String,
    pub(super) human_supported_note: &'static str,
}

pub(super) fn reserved_bits_unsupported_layout_context(
    schema: &SchemaDecl,
    field_index: Option<usize>,
    bit_width: i64,
) -> ReservedBitsUnsupportedLayoutContext {
    let previous_field = field_index
        .and_then(|index| index.checked_sub(1))
        .and_then(|index| schema.fields.get(index));
    let previous_previous_field = field_index
        .and_then(|index| index.checked_sub(2))
        .and_then(|index| schema.fields.get(index));
    let next_field = field_index.and_then(|index| schema.fields.get(index + 1));
    let previous_previous_visible_bit_width =
        previous_previous_field.and_then(|field| exact_width_schema_primitive_bit_width(&field.ty));
    let previous_visible_bit_width =
        previous_field.and_then(|field| exact_width_schema_primitive_bit_width(&field.ty));
    let next_visible_bit_width =
        next_field.and_then(|field| exact_width_schema_primitive_bit_width(&field.ty));

    let (supported_layout_family, human_supported_note) = reserved_bits_supported_layout_family(
        bit_width,
        previous_previous_visible_bit_width,
        previous_visible_bit_width,
        next_visible_bit_width,
    );
    ReservedBitsUnsupportedLayoutContext {
        supported_layout_family,
        previous_visible_bit_width,
        next_visible_bit_width,
        human_adjacent_note: reserved_bits_adjacent_width_note(
            previous_field,
            previous_visible_bit_width,
            next_field,
            next_visible_bit_width,
        ),
        human_supported_note,
    }
}

pub(super) fn reserved_bits_supported_layout_family(
    bit_width: i64,
    previous_previous_visible_bit_width: Option<u8>,
    previous_visible_bit_width: Option<u8>,
    next_visible_bit_width: Option<u8>,
) -> (&'static str, &'static str) {
    if previous_visible_bit_width.is_some() && next_visible_bit_width.is_some() {
        return (
            "middle_reserved_bits",
            "visible and reserved widths must complete one supported big-endian storage unit.",
        );
    }
    if previous_visible_bit_width.is_some()
        && suffix_packed_reserved_storage_bit_width(bit_width).is_some()
    {
        if previous_visible_bit_width == Some(8)
            && previous_previous_visible_bit_width
                .is_some_and(|width| i64::from(width) + 8 + bit_width == 16)
            && (1..=7).contains(&bit_width)
        {
            return (
                "suffix_reserved_group",
                "two visible widths plus the reserved width must complete the same two-byte big-endian storage unit.",
            );
        }
        return (
            "packed_reserved_suffix",
            "the previous visible width plus the reserved width must complete one supported big-endian storage unit.",
        );
    }
    if next_visible_bit_width.is_some() && packed_reserved_storage_bit_width(bit_width).is_some() {
        return (
            "packed_reserved_prefix",
            "the reserved width plus the next visible width must complete one supported big-endian storage unit.",
        );
    }
    if bit_width > 0 && bit_width <= 32 && bit_width % 8 == 0 {
        return (
            "byte_aligned_reserved_bits",
            "byte-aligned reserved fields are supported up to four bytes when the value fits the width.",
        );
    }
    (
        "bit_packed_reserved_group",
        "a bit-packed group must contain at least one visible field and complete one supported big-endian storage unit.",
    )
}

pub(super) fn packed_reserved_storage_bit_width(bit_width: i64) -> Option<i64> {
    if (1..=7).contains(&bit_width) {
        Some(8)
    } else if (9..=15).contains(&bit_width) {
        Some(16)
    } else if (17..=23).contains(&bit_width) {
        Some(24)
    } else if (25..=31).contains(&bit_width) {
        Some(32)
    } else {
        None
    }
}

pub(super) fn suffix_packed_reserved_storage_bit_width(bit_width: i64) -> Option<i64> {
    packed_reserved_storage_bit_width(bit_width).or_else(|| {
        if (33..=39).contains(&bit_width) {
            Some(40)
        } else if (41..=47).contains(&bit_width) {
            Some(48)
        } else {
            None
        }
    })
}

pub(super) fn reserved_bits_adjacent_width_note(
    previous_field: Option<&SchemaField>,
    previous_visible_bit_width: Option<u8>,
    next_field: Option<&SchemaField>,
    next_visible_bit_width: Option<u8>,
) -> String {
    let mut parts = Vec::new();
    if let (Some(field), Some(width)) = (previous_field, previous_visible_bit_width) {
        parts.push(format!("previous `{}` is {} bit(s)", field.name, width));
    }
    if let (Some(field), Some(width)) = (next_field, next_visible_bit_width) {
        parts.push(format!("next `{}` is {} bit(s)", field.name, width));
    }
    if parts.is_empty() {
        "No adjacent visible exact-width field participates in this unsupported layout.".to_string()
    } else {
        format!("Adjacent visible field widths: {}.", parts.join("; "))
    }
}
