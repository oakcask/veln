use super::*;

#[test]
fn byte_result_failure_diagnostic_projects_decode_error_reason() {
    let byte_diagnostic = JsonValue::object([
        ("kind", JsonValue::string("byte_diagnostic")),
        ("id", JsonValue::string("codec.invalid_input")),
        (
            "byte_offset",
            JsonValue::object([
                ("kind", JsonValue::string("ByteOffset")),
                ("value", JsonValue::Number(62)),
            ]),
        ),
        (
            "field_path",
            JsonValue::array([
                JsonValue::object([
                    ("kind", JsonValue::string("schema")),
                    ("name", JsonValue::string("ManualPacketWire")),
                ]),
                JsonValue::object([
                    ("kind", JsonValue::string("field")),
                    ("name", JsonValue::string("kind")),
                ]),
            ]),
        ),
        (
            "reason",
            JsonValue::string("kind value exceeds declared length"),
        ),
        (
            "field_path_display",
            JsonValue::string("ManualPacketWire.kind"),
        ),
        ("local_byte_offset", JsonValue::Number(2)),
        ("expected_count", JsonValue::Number(4)),
        ("available_count", JsonValue::Number(1)),
        ("byte_preview", byte_preview("aa")),
    ]);
    let failure = TestFailure::result_with_details(
        "WithReason(codec.invalid_input, ByteOffset(62), ManualPacketWire.kind, kind value exceeds declared length)".to_string(),
        None,
        Some(byte_diagnostic),
        None,
    );

    let diagnostic =
        byte_result_failure_diagnostic(&failure).expect("byte diagnostic should project");

    assert_eq!(diagnostic.id, "codec.invalid_input");
    assert_eq!(diagnostic.message, "decode error at byte offset 62");
    assert_eq!(diagnostic.related.len(), 6);
    assert_eq!(
        diagnostic.related[1].to_json(),
        "{\"message\":\"Decode failure reason: kind value exceeds declared length.\"}"
    );
    assert_eq!(
        diagnostic.related[2].to_json(),
        "{\"message\":\"Local byte offset: 2.\"}"
    );
    assert_eq!(
        diagnostic.related[3].to_json(),
        "{\"message\":\"Decoder expected 4 byte(s); 1 byte(s) were available.\"}"
    );
    assert_eq!(
        diagnostic.related[4].to_json(),
        "{\"message\":\"Nearby bytes: aa (showing 1 of 1 byte(s), complete).\"}"
    );
    assert_eq!(
        diagnostic.related[5].to_json(),
        "{\"message\":\"DecodeError value: WithReason(codec.invalid_input, ByteOffset(62), ManualPacketWire.kind, kind value exceeds declared length).\"}"
    );
}

#[test]
fn byte_result_failure_diagnostic_projects_schema_variant_refinement_result() {
    let byte_diagnostic = JsonValue::object([
        ("kind", JsonValue::string("byte_diagnostic")),
        (
            "id",
            JsonValue::string("schema.variant_refinement_mismatch"),
        ),
        (
            "byte_offset",
            JsonValue::object([
                ("kind", JsonValue::string("ByteOffset")),
                ("value", JsonValue::Number(19)),
            ]),
        ),
        (
            "field_path",
            JsonValue::array([
                JsonValue::object([
                    ("kind", JsonValue::string("schema")),
                    ("name", JsonValue::string("ConnectedPacket")),
                ]),
                JsonValue::object([
                    ("kind", JsonValue::string("field")),
                    ("name", JsonValue::string("state")),
                ]),
            ]),
        ),
        (
            "reason",
            JsonValue::string("actual variant `Closed`; expected one of `Connected`"),
        ),
    ]);
    let failure = TestFailure::result_with_details(
        "WithReason(schema.variant_refinement_mismatch, ByteOffset(19), /ConnectedPacket/state, actual variant `Closed`; expected one of `Connected`)".to_string(),
        None,
        Some(byte_diagnostic.clone()),
        None,
    );

    let diagnostic =
        byte_result_failure_diagnostic(&failure).expect("validation result should project");

    assert_eq!(diagnostic.id, "schema.variant_refinement_mismatch");
    assert_eq!(
        diagnostic.message,
        "schema variant refinement mismatch at byte offset 19"
    );
    assert_eq!(diagnostic.details, byte_diagnostic);
    assert_eq!(
        diagnostic.related[0].to_json(),
        "{\"message\":\"Field path: schema `ConnectedPacket` / field `state`.\"}"
    );
    assert_eq!(
        diagnostic.related[1].to_json(),
        "{\"message\":\"Variant mismatch reason: actual variant `Closed`; expected one of `Connected`.\"}"
    );
}

#[test]
fn byte_result_failure_diagnostic_projects_schema_validation_offset_result() {
    let byte_diagnostic = JsonValue::object([
        ("kind", JsonValue::string("byte_diagnostic")),
        ("id", JsonValue::string("schema.validation_offset_invalid")),
        (
            "byte_offset",
            JsonValue::object([
                ("kind", JsonValue::string("ByteOffset")),
                ("value", JsonValue::Number(-1)),
            ]),
        ),
        (
            "field_path",
            JsonValue::array([JsonValue::object([
                ("kind", JsonValue::string("schema")),
                ("name", JsonValue::string("ConnectedPacket")),
            ])]),
        ),
        (
            "reason",
            JsonValue::string("offset=-1; expected a non-negative ByteOffset"),
        ),
    ]);
    let failure = TestFailure::result_with_details(
        "WithReason(schema.validation_offset_invalid, ByteOffset(-1), /ConnectedPacket, offset=-1; expected a non-negative ByteOffset)".to_string(),
        None,
        Some(byte_diagnostic.clone()),
        None,
    );

    let diagnostic =
        byte_result_failure_diagnostic(&failure).expect("validation result should project");

    assert_eq!(diagnostic.id, "schema.validation_offset_invalid");
    assert_eq!(
        diagnostic.message,
        "schema validation offset is invalid at byte offset -1"
    );
    assert_eq!(diagnostic.details, byte_diagnostic);
    assert_eq!(
        diagnostic.related[0].to_json(),
        "{\"message\":\"Field path: schema `ConnectedPacket`.\"}"
    );
    assert_eq!(
        diagnostic.related[1].to_json(),
        "{\"message\":\"Invalid offset reason: offset=-1; expected a non-negative ByteOffset.\"}"
    );
}

#[test]
fn decode_failures_project_the_value_comparison_reason_and_original_error() {
    #[derive(Debug)]
    struct Case {
        name: &'static str,
        id: &'static str,
        offset: i64,
        field: &'static str,
        facts: Vec<(&'static str, JsonValue)>,
        reason: &'static str,
        failure: &'static str,
        message: &'static str,
        notes: [&'static str; 3],
    }
    let cases = [
        Case {
            name: "byte_result_failure_diagnostic_projects_checksum_mismatch_reason",
            id: "codec.checksum_mismatch",
            offset: 12,
            field: "checksum",
            facts: vec![
                ("expected_checksum", JsonValue::string("0xabcd")),
                ("actual_checksum", JsonValue::string("0x1234")),
            ],
            reason: "payload checksum did not match header checksum",
            failure: "WithReason(codec.checksum_mismatch, ByteOffset(12), ManualPacketWire.checksum, expected_checksum=0xabcd; actual_checksum=0x1234; reason=payload checksum did not match header checksum)",
            message: "checksum mismatch at byte offset 12",
            notes: [
                "{\"message\":\"Expected checksum `0xabcd`; actual checksum was `0x1234`.\"}",
                "{\"message\":\"Checksum failure reason: payload checksum did not match header checksum.\"}",
                "{\"message\":\"DecodeError value: WithReason(codec.checksum_mismatch, ByteOffset(12), ManualPacketWire.checksum, expected_checksum=0xabcd; actual_checksum=0x1234; reason=payload checksum did not match header checksum).\"}",
            ],
        },
        Case {
            name: "byte_result_failure_diagnostic_projects_length_mismatch_reason",
            id: "codec.length_mismatch",
            offset: 9,
            field: "payload",
            facts: vec![
                ("expected_length", JsonValue::Number(4)),
                ("actual_length", JsonValue::Number(3)),
            ],
            reason: "payload length did not match header length",
            failure: "WithReason(codec.length_mismatch, ByteOffset(9), ManualPacketWire.payload, expected_length=4; actual_length=3; reason=payload length did not match header length)",
            message: "length mismatch at byte offset 9",
            notes: [
                "{\"message\":\"Expected length 4; actual length was 3.\"}",
                "{\"message\":\"Length mismatch reason: payload length did not match header length.\"}",
                "{\"message\":\"DecodeError value: WithReason(codec.length_mismatch, ByteOffset(9), ManualPacketWire.payload, expected_length=4; actual_length=3; reason=payload length did not match header length).\"}",
            ],
        },
        Case {
            name: "byte_result_failure_diagnostic_projects_payload_length_mismatch_reason",
            id: "codec.payload_length_mismatch",
            offset: 21,
            field: "payload",
            facts: vec![
                ("expected_payload_length", JsonValue::Number(8)),
                ("actual_payload_length", JsonValue::Number(5)),
            ],
            reason: "payload length did not match frame header",
            failure: "WithReason(codec.payload_length_mismatch, ByteOffset(21), ManualPacketWire.payload, expected_payload_length=8; actual_payload_length=5; reason=payload length did not match frame header)",
            message: "payload length mismatch at byte offset 21",
            notes: [
                "{\"message\":\"Expected payload length 8; actual payload length was 5.\"}",
                "{\"message\":\"Payload length mismatch reason: payload length did not match frame header.\"}",
                "{\"message\":\"DecodeError value: WithReason(codec.payload_length_mismatch, ByteOffset(21), ManualPacketWire.payload, expected_payload_length=8; actual_payload_length=5; reason=payload length did not match frame header).\"}",
            ],
        },
        Case {
            name: "byte_result_failure_diagnostic_projects_padding_mismatch_reason",
            id: "codec.padding_mismatch",
            offset: 24,
            field: "padding",
            facts: vec![
                ("expected_padding_length", JsonValue::Number(2)),
                ("actual_padding_length", JsonValue::Number(5)),
            ],
            reason: "DATA padding did not match payload boundary",
            failure: "WithReason(codec.padding_mismatch, ByteOffset(24), ManualPacketWire.padding, expected_padding_length=2; actual_padding_length=5; reason=DATA padding did not match payload boundary)",
            message: "padding mismatch at byte offset 24",
            notes: [
                "{\"message\":\"Expected padding length 2; actual padding length was 5.\"}",
                "{\"message\":\"Padding mismatch reason: DATA padding did not match payload boundary.\"}",
                "{\"message\":\"DecodeError value: WithReason(codec.padding_mismatch, ByteOffset(24), ManualPacketWire.padding, expected_padding_length=2; actual_padding_length=5; reason=DATA padding did not match payload boundary).\"}",
            ],
        },
        Case {
            name: "byte_result_failure_diagnostic_projects_integer_out_of_range_reason",
            id: "codec.integer_out_of_range",
            offset: 17,
            field: "stream_id",
            facts: vec![
                ("byte_width", JsonValue::Number(4)),
                ("min_value", JsonValue::Number(0)),
                ("max_value", JsonValue::Number(2147483647)),
                ("actual_value", JsonValue::Number(2147483648)),
            ],
            reason: "decoded value exceeds signed integer range",
            failure: "WithReason(codec.integer_out_of_range, ByteOffset(17), ManualPacketWire.stream_id, byte_width=4; min_value=0; max_value=2147483647; actual_value=2147483648; reason=decoded value exceeds signed integer range)",
            message: "integer out of range at byte offset 17",
            notes: [
                "{\"message\":\"4-byte integer expected value between 0 and 2147483647; actual value was 2147483648.\"}",
                "{\"message\":\"Integer conversion reason: decoded value exceeds signed integer range.\"}",
                "{\"message\":\"DecodeError value: WithReason(codec.integer_out_of_range, ByteOffset(17), ManualPacketWire.stream_id, byte_width=4; min_value=0; max_value=2147483647; actual_value=2147483648; reason=decoded value exceeds signed integer range).\"}",
            ],
        },
        Case {
            name: "byte_result_failure_diagnostic_projects_sequence_mismatch_reason",
            id: "codec.sequence_mismatch",
            offset: 13,
            field: "sequence",
            facts: vec![
                (
                    "expected_sequence",
                    JsonValue::string("client_preface,settings"),
                ),
                ("actual_sequence", JsonValue::string("settings")),
            ],
            reason: "frame sequence violated protocol state",
            failure: "WithReason(codec.sequence_mismatch, ByteOffset(13), ManualPacketWire.sequence, expected_sequence=client_preface,settings; actual_sequence=settings; reason=frame sequence violated protocol state)",
            message: "sequence mismatch at byte offset 13",
            notes: [
                "{\"message\":\"Expected sequence `client_preface,settings`; actual sequence was `settings`.\"}",
                "{\"message\":\"Sequence mismatch reason: frame sequence violated protocol state.\"}",
                "{\"message\":\"DecodeError value: WithReason(codec.sequence_mismatch, ByteOffset(13), ManualPacketWire.sequence, expected_sequence=client_preface,settings; actual_sequence=settings; reason=frame sequence violated protocol state).\"}",
            ],
        },
        Case {
            name: "byte_result_failure_diagnostic_projects_tag_mismatch_reason",
            id: "codec.tag_mismatch",
            offset: 14,
            field: "kind",
            facts: vec![
                ("expected_tag", JsonValue::string("DATA")),
                ("actual_tag", JsonValue::string("HEADERS")),
            ],
            reason: "dispatch tag did not match selected payload",
            failure: "WithReason(codec.tag_mismatch, ByteOffset(14), ManualPacketWire.kind, expected_tag=DATA; actual_tag=HEADERS; reason=dispatch tag did not match selected payload)",
            message: "tag mismatch at byte offset 14",
            notes: [
                "{\"message\":\"Expected tag `DATA`; actual tag was `HEADERS`.\"}",
                "{\"message\":\"Tag mismatch reason: dispatch tag did not match selected payload.\"}",
                "{\"message\":\"DecodeError value: WithReason(codec.tag_mismatch, ByteOffset(14), ManualPacketWire.kind, expected_tag=DATA; actual_tag=HEADERS; reason=dispatch tag did not match selected payload).\"}",
            ],
        },
        Case {
            name: "byte_result_failure_diagnostic_projects_magic_mismatch_reason",
            id: "codec.magic_mismatch",
            offset: 18,
            field: "magic",
            facts: vec![
                ("expected_magic", JsonValue::string("VELN")),
                ("actual_magic", JsonValue::string("VEIN")),
            ],
            reason: "file magic did not match expected signature",
            failure: "WithReason(codec.magic_mismatch, ByteOffset(18), ManualPacketWire.magic, expected_magic=VELN; actual_magic=VEIN; reason=file magic did not match expected signature)",
            message: "magic mismatch at byte offset 18",
            notes: [
                "{\"message\":\"Expected magic `VELN`; actual magic was `VEIN`.\"}",
                "{\"message\":\"Magic mismatch reason: file magic did not match expected signature.\"}",
                "{\"message\":\"DecodeError value: WithReason(codec.magic_mismatch, ByteOffset(18), ManualPacketWire.magic, expected_magic=VELN; actual_magic=VEIN; reason=file magic did not match expected signature).\"}",
            ],
        },
    ];
    let mut failures = Vec::new();
    for case in cases {
        let result = std::panic::catch_unwind(|| {
            let mut entries = vec![
                ("kind", JsonValue::string("byte_diagnostic")),
                ("id", JsonValue::string(case.id)),
                (
                    "byte_offset",
                    JsonValue::object([
                        ("kind", JsonValue::string("ByteOffset")),
                        ("value", JsonValue::Number(case.offset)),
                    ]),
                ),
                (
                    "field_path",
                    JsonValue::array([
                        JsonValue::object([
                            ("kind", JsonValue::string("schema")),
                            ("name", JsonValue::string("ManualPacketWire")),
                        ]),
                        JsonValue::object([
                            ("kind", JsonValue::string("field")),
                            ("name", JsonValue::string(case.field)),
                        ]),
                    ]),
                ),
            ];
            entries.extend_from_slice(&case.facts);
            entries.push(("reason", JsonValue::string(case.reason)));
            entries.push((
                "field_path_display",
                JsonValue::string(format!("ManualPacketWire.{}", case.field)),
            ));
            let failure = TestFailure::result_with_details(
                case.failure.to_string(),
                None,
                Some(JsonValue::object(entries)),
                None,
            );
            let diagnostic =
                byte_result_failure_diagnostic(&failure).expect("byte diagnostic should project");
            assert_eq!(diagnostic.id, case.id);
            assert_eq!(diagnostic.message, case.message);
            assert_eq!(diagnostic.related.len(), 4, "{:?}", diagnostic.related);
            for (actual, expected) in diagnostic.related[1..].iter().zip(case.notes) {
                assert_eq!(actual.to_json(), expected);
            }
        });
        if let Err(error) = result {
            let reason = error
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| error.downcast_ref::<&str>().copied())
                .unwrap_or("unexpected panic");
            failures.push(format!("{}: {case:?}\n{reason}", case.name));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
