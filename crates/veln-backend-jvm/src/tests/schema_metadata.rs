use super::*;

// Backend ABI regression: the same schema must work as flat runtime arguments
// and as metadata nested beneath a repeat or dispatch. The asymmetric bytes,
// reserved value and predicate distinguish metadata positions, not library APIs.
#[test]
fn schema_metadata_preserves_direct_and_nested_codec_layouts() {
    let ir = lower_to_ir(
        r#"
schema Payload
  format binary
  version: UInt8 where version == 1
  padding: ReservedBits(8, 7)
  value: UInt16le
  validate value == 4660
end
schema Repeated
  format binary
  count: UInt8
  items: Repeat(count, Payload)
end
schema Dispatched
  format binary
  kind: UInt8
  payload: Dispatch(kind, 3 => Payload)
end
pub fn main() -> Result<(), String> effects [stdio]
  let offset = byte_offset(0)?
  let size = byte_count(4)?
  let bytes = byte_chunk_from_hex("01073412")?
  let view = byte_view(bytes, offset, size)?
  let _ = match byte_decode_payload(view)
    Ok(value) => stdio::println(int_to_string(value.value))
    Err(_) => stdio::println("direct decode failed")
  end
  let _ = match byte_encode_payload({version: 1, value: 4660})
    Ok(encoded) => begin
      stdio::println(int_to_string(byte_read_u32_be(byte_view(encoded, offset, size)?)?))
      match byte_decode_payload(byte_view(encoded, offset, size)?)
      Ok(value) => stdio::println(int_to_string(value.value))
      Err(_) => stdio::println("direct roundtrip failed")
      end
    end
    Err(_) => stdio::println("direct encode failed")
  end
  let item = {version: 1, value: 4660}
  let _ = match byte_encode_repeated({count: 1, items: list_cons(item, list_nil())})
    Ok(encoded) => begin
      stdio::println(int_to_string(byte_read_u40_be(byte_view(encoded, offset, byte_count(5)?)?)?))
      match byte_decode_repeated(byte_view(encoded, offset, byte_count(5)?)?)
      Ok(value) => match value.items
        Cons(first, Nil) => stdio::println(int_to_string(first.value))
        _ => stdio::println("wrong repeat count")
      end
      Err(_) => stdio::println("repeat decode failed")
      end
    end
    Err(_) => stdio::println("repeat encode failed")
  end
  let _ = match byte_encode_dispatched({kind: 3, payload: item})
    Ok(encoded) => begin
      stdio::println(int_to_string(byte_read_u40_be(byte_view(encoded, offset, byte_count(5)?)?)?))
      match byte_decode_dispatched(byte_view(encoded, offset, byte_count(5)?)?)
      Ok(value) => stdio::println(int_to_string(value.payload.value))
      Err(_) => stdio::println("dispatch decode failed")
      end
    end
    Err(_) => stdio::println("dispatch encode failed")
  end
  let invalid = byte_chunk_from_hex("0302073412")?
  let _ = match byte_decode_dispatched(byte_view(invalid, offset, byte_count(5)?)?)
    Err(error) => stdio::println(error)
    _ => stdio::println("nested predicate was not checked")
  end
  let rejected = byte_chunk_from_hex("0301073512")?
  let _ = match byte_decode_dispatched(byte_view(rejected, offset, byte_count(5)?)?)
    Err(error) => stdio::println(error)
    _ => stdio::println("nested schema validation was not checked")
  end
  Ok(())
end
"#,
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("schema-metadata-layout", &program, &[])
    else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "4660\n17249298\n4660\n4312216594\n4660\n12902151186\n4660\n",
            "RuntimeDiagnostic(schema.fixed_field_mismatch, fixed field mismatch at byte offset 1, ",
            "ByteDiagnostic(ByteOffset(1), Cons(RuntimeDiagnosticFieldPathSegment(schema, Dispatched), ",
            "Cons(RuntimeDiagnosticFieldPathSegment(field, payload), ",
            "Cons(RuntimeDiagnosticFieldPathSegment(schema, Payload), ",
            "Cons(RuntimeDiagnosticFieldPathSegment(field, version), Nil)))), ",
            "FixedValueFacts(1, 2), RuntimeBytePreview(02073412, ByteCount(4), ByteCount(4), false)))\n",
            "schema validation failed at byte offset 5\n"
        )
    );
}
