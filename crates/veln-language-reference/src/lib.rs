mod digest;
mod markdown;

use digest::{RENDERED_DIGEST_DOMAIN, catalog_digest, hex_lower};
pub use markdown::{
    LANGUAGE_REFERENCE_MARKDOWN_MEDIA_TYPE, LANGUAGE_REFERENCE_RESOURCE_BYTE_LIMIT,
    RenderedLanguageReference, RenderedResource, render_language_reference,
    rendered_language_reference_digest,
};

pub const CHECKED_ARTIFACT: &str = include_str!(concat!(env!("OUT_DIR"), "/catalog.json"));
const CATALOG_DIGEST: &str = include_str!(concat!(env!("OUT_DIR"), "/catalog.sha256"));
const RENDERED_DIGEST: &str = include_str!(concat!(env!("OUT_DIR"), "/markdown.sha256"));

pub fn checked_catalog_bytes() -> &'static str {
    CHECKED_ARTIFACT
}
pub fn checked_catalog_digest() -> &'static str {
    CATALOG_DIGEST.trim()
}
pub fn checked_rendered_digest() -> &'static str {
    RENDERED_DIGEST.trim()
}

pub fn render_checked_language_reference() -> Result<RenderedLanguageReference, String> {
    render_language_reference(checked_catalog_bytes(), checked_catalog_digest())
}

pub fn verify_checked_digest() -> Result<(), String> {
    if catalog_digest(CHECKED_ARTIFACT.as_bytes()) != checked_catalog_digest() {
        return Err("language-reference embedded catalog digest mismatch".into());
    }
    let rendered = render_checked_language_reference()?;
    if rendered_language_reference_digest(&rendered) != checked_rendered_digest() {
        return Err("language-reference embedded Markdown digest mismatch".into());
    }
    Ok(())
}

#[cfg(test)]
mod generation;
