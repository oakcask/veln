pub(in super::super) const RUNTIME_RESULT_DIAGNOSTIC_TRACE_HARNESS: &str = r#"
public final class RuntimeResultDiagnosticTraceHarness {
    public static void main(String[] args) {
        Object schemaEncodeError = VelnRuntime.adt(
            "EncodeError::EncodeError",
            new Object[] {
                "schema.encode_value_unrepresentable",
                "Packet.value",
                "too large"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(schemaEncodeError));

        Object codecEncodeError = VelnRuntime.adt(
            "EncodeError::EncodeError",
            new Object[] {
                "codec.encode_value_unrepresentable",
                "Packet.value",
                "too large"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(codecEncodeError));

        Object decodeError = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.decode_failed",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(7) }),
                "Packet.value",
                "plain reason"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(decodeError));

        Object lengthMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.length_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(9) }),
                "Packet.payload",
                "expected_length=4; actual_length=3; reason=payload length did not match header length"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(lengthMismatch));

        Object plainLengthMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.length_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(10) }),
                "Packet.payload",
                "plain length mismatch"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(plainLengthMismatch));

        Object payloadLengthMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.payload_length_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(21) }),
                "Packet.payload",
                "expected_payload_length=8; actual_payload_length=5; reason=payload length did not match frame header"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(payloadLengthMismatch));

        Object plainPayloadLengthMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.payload_length_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(22) }),
                "Packet.payload",
                "plain payload length mismatch"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(plainPayloadLengthMismatch));

        Object paddingMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.padding_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(24) }),
                "Packet.padding",
                "expected_padding_length=2; actual_padding_length=5; reason=DATA padding did not match payload boundary"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(paddingMismatch));

        Object plainPaddingMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.padding_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(25) }),
                "Packet.padding",
                "plain padding mismatch"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(plainPaddingMismatch));

        Object integerOutOfRange = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.integer_out_of_range",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(17) }),
                "Packet.stream_id",
                "byte_width=4; min_value=0; max_value=2147483647; actual_value=2147483648; reason=decoded value exceeds signed integer range"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(integerOutOfRange));

        Object plainIntegerOutOfRange = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.integer_out_of_range",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(18) }),
                "Packet.stream_id",
                "plain integer conversion failure"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(plainIntegerOutOfRange));

        Object sequenceMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.sequence_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(13) }),
                "Packet.sequence",
                "expected_sequence=client_preface,settings; actual_sequence=settings; reason=frame sequence violated protocol state"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(sequenceMismatch));

        Object versionMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.version_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(3) }),
                "Packet.version",
                "expected_version=2; actual_version=1; reason=codec version is not supported"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(versionMismatch));

        Object tagMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.tag_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(14) }),
                "Packet.kind",
                "expected_tag=DATA; actual_tag=HEADERS; reason=dispatch tag did not match selected payload"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(tagMismatch));

        Object plainTagMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.tag_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(15) }),
                "Packet.kind",
                "plain tag mismatch"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(plainTagMismatch));

        Object magicMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.magic_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(18) }),
                "Packet.magic",
                "expected_magic=VELN; actual_magic=VEIN; reason=file magic did not match expected signature"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(magicMismatch));

        Object plainMagicMismatch = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.magic_mismatch",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(19) }),
                "Packet.magic",
                "plain magic mismatch"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(plainMagicMismatch));

        Object unsupportedFeature = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.unsupported_feature",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(27) }),
                "Packet.extension",
                "feature=dynamic_table_size_update; reason=dynamic table size updates are disabled for this profile"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(unsupportedFeature));

        Object plainUnsupportedFeature = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.unsupported_feature",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(28) }),
                "Packet.extension",
                "plain unsupported feature"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(plainUnsupportedFeature));

        Object trailingInput = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.trailing_input",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(5) }),
                "Packet.payload",
                "consumed_count=5; available_count=8; remaining_count=3; reason=packet decoder completed before the bounded input ended"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(trailingInput));

        Object malformedTrailingInput = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.trailing_input",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(6) }),
                "Packet.payload",
                "consumed_count=5; available_count=8; remaining_count=4; reason=inconsistent counts"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(malformedTrailingInput));

        Object bytes = ((VelnRuntime.Result) VelnRuntime.byteChunkFromHex("0102030405")).value();
        Object view = ((VelnRuntime.Result) VelnRuntime.byteView(
            bytes,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(2) }),
            VelnRuntime.adt("ByteCount", new Object[] { Long.valueOf(3) })
        )).value();
        Object byteReadReason = ((VelnRuntime.Result) VelnRuntime.byteReadU32Be(view)).value();
        Object contextualDecodeError = VelnRuntime.adt(
            "DecodeError::WithReason",
            new Object[] {
                "codec.invalid_input",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(42) }),
                "ManualPacket.checksum",
                byteReadReason
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(contextualDecodeError));

        Object plainDecodeError = VelnRuntime.adt(
            "DecodeError::WithoutReason",
            new Object[] {
                "codec.consumed_count_invalid",
                VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(11) }),
                "Packet.count"
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(plainDecodeError));

        Object oversizedDecoded = VelnRuntime.adt(
            "DecodeStep::Decoded",
            new Object[] {
                Long.valueOf(7),
                VelnRuntime.adt("ByteCount", new Object[] { Long.valueOf(5) })
            }
        );
        Object oversizedInvalidStep = VelnRuntime.validateCodecDecodeStep(
            view,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(21) }),
            oversizedDecoded,
            "Packet.count"
        );
        VelnRuntime.recordResultFailure(
            VelnRuntime.Result.err(VelnRuntime.adtPayload(oversizedInvalidStep, 0))
        );

        Object negativeDecoded = VelnRuntime.adt(
            "DecodeStep::Decoded",
            new Object[] {
                Long.valueOf(7),
                VelnRuntime.adt("ByteCount", new Object[] { Long.valueOf(-1) })
            }
        );
        Object negativeInvalidStep = VelnRuntime.validateCodecDecodeStep(
            view,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(22) }),
            negativeDecoded,
            "Packet.count"
        );
        VelnRuntime.recordResultFailure(
            VelnRuntime.Result.err(VelnRuntime.adtPayload(negativeInvalidStep, 0))
        );

        Object needMore = VelnRuntime.adt(
            "DecodeStep::NeedMore",
            new Object[] {
                VelnRuntime.adt(
                    "DecodeReadiness::NeedBytes",
                    new Object[] {
                        VelnRuntime.adt("ByteCount", new Object[] { Long.valueOf(5) })
                    }
                )
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(needMore));

        Object needEnd = VelnRuntime.adt(
            "DecodeStep::NeedMore",
            new Object[] {
                VelnRuntime.adt("DecodeReadiness::NeedEnd", new Object[] {})
            }
        );
        VelnRuntime.recordResultFailure(VelnRuntime.Result.err(needEnd));
    }
}
"#;
