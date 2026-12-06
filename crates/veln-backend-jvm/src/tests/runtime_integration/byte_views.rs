use super::*;

#[test]
fn jvm_runtime_reads_and_writes_byte_views_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir(concat!(
        "schema WidthFixture\n",
        "  format binary\n",
        "  short_value: UInt16be\n",
        "  wide_value: UInt32be\n",
        "end\n",
        "schema ValidationFixture\n",
        "  format binary\n",
        "  length: UInt24be\n",
        "  padding_length: UInt8 where padding_length <= length\n",
        "end\n",
        "pub fn decode_width_fixture(view: ByteView) -> Result<{short_value: Int, wide_value: Int}, String>\n",
        "  byte_decode_width_fixture(view)\n",
        "end\n",
        "pub fn decode_validation_fixture(view: ByteView) -> Result<{length: Int, padding_length: Int}, String>\n",
        "  byte_decode_validation_fixture(view)\n",
        "end\n",
        "pub fn main() -> ()\n",
        "  ()\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-byte-view",
        "RuntimeByteViewHarness.java",
        RUNTIME_BYTE_VIEW_HARNESS,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "Ok(1)\n",
            "Ok(258)\n",
            "Ok(66051)\n",
            "Ok(513)\n",
            "Ok(197121)\n",
            "ByteCount(3)\n",
            "Ok(258)\n",
            "Ok(3)\n",
            "Ok(515)\n",
            "Cons(ByteChunk([Byte(1), Byte(2)]), Cons(ByteChunk([Byte(3)]), Nil))\n",
            "Err(byte view count exceeds view length)\n",
            "Ok(16909311)\n",
            "Ok(2147483647)\n",
            "Ok(4294967295)\n",
            "Ok(1099511627775)\n",
            "Ok(281474976710655)\n",
            "Ok(2147483647)\n",
            "Ok(4294967295)\n",
            "Ok(1099511627775)\n",
            "Ok(281474976710655)\n",
            "Ok(9223372036854775807)\n",
            "Ok(9223372036854775807)\n",
            "Ok(ByteChunk([Byte(52), Byte(18)]))\n",
            "Ok(ByteChunk([Byte(3), Byte(2), Byte(1)]))\n",
            "Ok(ByteChunk([Byte(4), Byte(3), Byte(2), Byte(1)]))\n",
            "Err(byte read requires 3 bytes but view has 2)\n",
            "Err(byte read requires 3 bytes but view has 2)\n",
            "Err(byte view range exceeds chunk length)\n",
            "Err(byte_write_u8_be value must be between 0 and 255)\n",
            "Err(byte_write_u32_le value must be between 0 and 4294967295)\n",
            "Err(byte_read_u31_be value exceeds maximum 2147483647)\n",
            "Err(byte_read_u31_le value exceeds maximum 2147483647)\n",
            "Err(byte_read_u64_be value exceeds maximum 9223372036854775807)\n",
            "Err(byte_read_u64_le value exceeds maximum 9223372036854775807)\n",
            "Ok({length=5, kind=1, flags=4, stream_id=1})\n",
            "Ok({short_value=4660, wide_value=3735928559})\n",
            "Ok({length=5, padding_length=4})\n",
            "Err(schema validation failed at byte offset 3)\n",
            "Err(reserved bits mismatch at byte offset 5)\n",
        )
    );
}

#[test]
fn jvm_runtime_byte_chunk_slicing_has_linear_work_and_bounded_retention_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-byte-chunk-slice-work",
        "ByteChunkSliceWorkHarness.java",
        include_str!("../../../test-support/ByteChunkSliceWorkHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "byte chunk slicing remained linear and retention stayed bounded\n"
    );
}

#[test]
fn io_copy_partial_writes_materialize_suffixes_with_linear_work_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_with_standard_modules_to_ir(include_str!(
        "../../../test-support/io_copy_suffix_work.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "io-copy-suffix-work",
        "IoCopySuffixWorkHarness.java",
        include_str!("../../../test-support/IoCopySuffixWorkHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "copy suffix materialization remained within its linear bound\n"
    );
}
