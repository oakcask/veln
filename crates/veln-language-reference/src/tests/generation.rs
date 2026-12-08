use super::*;

#[test]
fn embedded_catalog_matches_generation_from_actual_rules() {
    let generated = generate_checked_catalog(&repo_root()).unwrap();
    assert_eq!(generated.bytes, checked_catalog_bytes());
    assert_eq!(generated.digest, checked_catalog_digest());
    assert_eq!(generated.rendered_digest, checked_rendered_digest());
    verify_checked_digest().unwrap();
}

#[test]
fn generation_is_deterministic_and_sensitive_to_authoritative_inputs() {
    let repo = repo_root();
    let grammar = StaticGrammar(MINI_GRAMMAR);
    let descriptors = topic_descriptors();
    let baseline = generate_catalog_with_inputs(
        &repo,
        &grammar,
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
    )
    .unwrap();
    let again = generate_catalog_with_inputs(
        &repo,
        &grammar,
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
    )
    .unwrap();
    assert_eq!(baseline, again);
    let mut changed = descriptors.clone();
    changed[0].summary = "Changed summary.";
    let changed = generate_catalog_with_inputs(
        &repo,
        &grammar,
        &changed,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
    )
    .unwrap();
    assert_ne!(baseline.bytes, changed.bytes);
    assert_ne!(baseline.digest, changed.digest);
    assert_ne!(baseline.rendered_digest, changed.rendered_digest);
    let examples = StaticExamples(selected_examples(&descriptors, "changed example\n"));
    let changed = generate_catalog_with_sources(
        &repo,
        &grammar,
        &examples,
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
    )
    .unwrap();
    assert_ne!(baseline.digest, changed.digest);
}

#[test]
fn generation_rejects_oversized_resources() {
    let descriptors = topic_descriptors();
    let source = "a".repeat(LANGUAGE_REFERENCE_RESOURCE_BYTE_LIMIT);
    let error = generate_catalog_with_sources(
        &repo_root(),
        &StaticGrammar(MINI_GRAMMAR),
        &StaticExamples(selected_examples(&descriptors, &source)),
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
    )
    .unwrap_err();
    assert!(error.contains("above the 262144 byte limit"));
}

#[test]
fn selected_source_only_receives_newline_normalization() {
    assert_eq!(normalize_source_text("e\u{301}\r\n"), "e\u{301}\n");
    assert_ne!(
        normalize_source_text("e\u{301}\r\n"),
        normalize_catalog_text("e\u{301}\r\n")
    );
}
