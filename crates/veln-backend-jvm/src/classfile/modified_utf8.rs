const MAX_MODIFIED_UTF8_BYTES_PER_UTF8_BYTE: usize = 2;

pub(super) fn modified_utf8_chunks(value: &str) -> Vec<&str> {
    if value.len() <= usize::from(u16::MAX) / MAX_MODIFIED_UTF8_BYTES_PER_UTF8_BYTE {
        return vec![value];
    }

    let mut chunks = Vec::new();
    let mut chunk_start = 0;
    let mut chunk_len = 0;
    for (index, scalar) in value.char_indices() {
        let scalar_len = modified_utf8_scalar_len(scalar);
        if chunk_len + scalar_len > usize::from(u16::MAX) {
            chunks.push(&value[chunk_start..index]);
            chunk_start = index;
            chunk_len = 0;
        }
        chunk_len += scalar_len;
    }
    chunks.push(&value[chunk_start..]);
    chunks
}

fn modified_utf8_scalar_len(scalar: char) -> usize {
    match u32::from(scalar) {
        0 => 2,
        1..=0x7f => 1,
        0x80..=0x7ff => 2,
        0x800..=0xffff => 3,
        _ => 6,
    }
}

pub(super) fn encode_modified_utf8(value: &str) -> Option<Vec<u8>> {
    if value.is_ascii() && !value.as_bytes().contains(&0) {
        return u16::try_from(value.len())
            .ok()
            .map(|_| value.as_bytes().to_vec());
    }
    let mut encoded = Vec::with_capacity(value.len());
    for scalar in value.chars() {
        let scalar = u32::from(scalar);
        if scalar == 0 {
            extend_modified_utf8(&mut encoded, &[0xc0, 0x80])?;
        } else if scalar <= 0x7f {
            extend_modified_utf8(&mut encoded, &[scalar as u8])?;
        } else if scalar <= 0x7ff {
            extend_modified_utf8(
                &mut encoded,
                &[(0xc0 | (scalar >> 6)) as u8, (0x80 | (scalar & 0x3f)) as u8],
            )?;
        } else if scalar <= 0xffff {
            encode_modified_utf8_code_unit(&mut encoded, scalar as u16)?;
        } else {
            let supplementary = scalar - 0x1_0000;
            let high_surrogate = 0xd800 | (supplementary >> 10) as u16;
            let low_surrogate = 0xdc00 | (supplementary & 0x3ff) as u16;
            encode_modified_utf8_code_unit(&mut encoded, high_surrogate)?;
            encode_modified_utf8_code_unit(&mut encoded, low_surrogate)?;
        }
    }
    Some(encoded)
}

fn encode_modified_utf8_code_unit(encoded: &mut Vec<u8>, code_unit: u16) -> Option<()> {
    extend_modified_utf8(
        encoded,
        &[
            (0xe0 | (code_unit >> 12)) as u8,
            (0x80 | ((code_unit >> 6) & 0x3f)) as u8,
            (0x80 | (code_unit & 0x3f)) as u8,
        ],
    )
}

fn extend_modified_utf8(encoded: &mut Vec<u8>, bytes: &[u8]) -> Option<()> {
    if encoded.len().checked_add(bytes.len())? > usize::from(u16::MAX) {
        return None;
    }
    encoded.extend_from_slice(bytes);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modified_utf8_encodes_null_and_supplementary_scalars() {
        assert_eq!(encode_modified_utf8("\0"), Some(vec![0xc0, 0x80]));
        assert_eq!(
            encode_modified_utf8("😀"),
            Some(vec![0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x80])
        );
    }

    #[test]
    fn modified_utf8_ascii_values_observe_the_encoded_byte_limit() {
        assert_eq!(encode_modified_utf8(""), Some(Vec::new()));
        let boundary = "a".repeat(usize::from(u16::MAX));
        assert_eq!(
            encode_modified_utf8(&boundary),
            Some(boundary.as_bytes().to_vec())
        );
        assert!(encode_modified_utf8(&(boundary + "a")).is_none());
    }

    #[test]
    fn modified_utf8_encodes_each_scalar_width() {
        assert_eq!(
            encode_modified_utf8("A\u{80}\u{800}"),
            Some(vec![0x41, 0xc2, 0x80, 0xe0, 0xa0, 0x80])
        );
    }

    #[test]
    fn modified_utf8_accepts_exactly_65535_encoded_bytes() {
        let value = format!("{}a", "\0".repeat(32_767));

        let encoded = encode_modified_utf8(&value).expect("boundary value should be accepted");

        assert_eq!(value.len(), 32_768);
        assert_eq!(encoded.len(), usize::from(u16::MAX));
    }

    #[test]
    fn modified_utf8_rejects_65536_encoded_bytes() {
        let value = "\0".repeat(32_768);

        assert!(encode_modified_utf8(&value).is_none());
        assert_eq!(value.len(), 32_768);
    }

    #[test]
    fn modified_utf8_chunks_preserve_scalar_boundaries_and_complete_text() {
        let value = format!("{}😀\0tail", "x".repeat(65_534));

        let chunks = modified_utf8_chunks(&value);

        assert_eq!(chunks.concat(), value);
        assert_eq!(chunks.len(), 2);
        assert!(
            chunks
                .iter()
                .all(|chunk| encode_modified_utf8(chunk).is_some())
        );
        assert_eq!(chunks[1], "😀\0tail");
    }

    #[test]
    fn modified_utf8_expansion_bound_covers_every_unicode_scalar_and_is_tight() {
        let mut utf8 = [0; 4];
        for scalar in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
            let text = scalar.encode_utf8(&mut utf8);
            let encoded = encode_modified_utf8(text).unwrap();
            assert_eq!(
                encoded.len(),
                modified_utf8_scalar_len(scalar),
                "{scalar:?}"
            );
            assert!(
                encoded.len() <= text.len() * MAX_MODIFIED_UTF8_BYTES_PER_UTF8_BYTE,
                "{scalar:?}"
            );
        }
        assert_eq!(
            encode_modified_utf8("\0").unwrap().len(),
            "\0".len() * MAX_MODIFIED_UTF8_BYTES_PER_UTF8_BYTE,
        );
    }

    #[test]
    fn modified_utf8_chunks_respect_the_worst_case_byte_expansion() {
        for (text, expected_chunks) in [
            ("a".repeat(65_535), 1),
            ("\0".repeat(32_767), 1),
            ("😀".repeat(8_191), 1),
            ("\0".repeat(32_768), 2),
        ] {
            let chunks = modified_utf8_chunks(&text);
            assert_eq!(chunks.len(), expected_chunks);
            assert_eq!(chunks.concat(), text);
            assert!(
                chunks
                    .iter()
                    .all(|chunk| encode_modified_utf8(chunk).is_some())
            );
        }
    }
}
