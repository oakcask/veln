use sha2::{Digest, Sha256};

pub const DIGEST_DOMAIN: &[u8] = b"veln-language-reference/v1\0";
pub const RENDERED_DIGEST_DOMAIN: &[u8] = b"veln-language-reference-markdown/v1\0";

pub(crate) fn catalog_digest(bytes: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(DIGEST_DOMAIN);
    digest.update((bytes.len() as u64).to_be_bytes());
    digest.update(bytes);
    hex_lower(&digest.finalize())
}

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}
