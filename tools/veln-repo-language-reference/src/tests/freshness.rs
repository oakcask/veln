use super::*;

#[test]
fn checked_artifact_digest_matches_checked_digest() {
    verify_checked_digest().unwrap();
}

#[test]
fn freshness_detects_artifact_and_digest_mismatches() {
    let repo = repo_root();
    let grammar = StaticGrammar(MINI_GRAMMAR);
    let descriptors = topic_descriptors();
    let generated = generate_catalog_with_inputs(
        &repo,
        &grammar,
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
    )
    .unwrap();
    let artifact_mismatch = verify_freshness_against_sources(
        &repo,
        &grammar,
        &RepositoryExampleSource,
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
        FreshnessBaseline {
            artifact: "{}\n",
            digest: &generated.digest,
            rendered_digest: &generated.rendered_digest,
        },
    )
    .unwrap_err();
    assert!(!artifact_mismatch.artifact_matches);
    assert!(artifact_mismatch.digest_matches);

    let digest_mismatch = verify_freshness_against_sources(
        &repo,
        &grammar,
        &RepositoryExampleSource,
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
        FreshnessBaseline {
            artifact: &generated.bytes,
            digest: checked_catalog_digest(),
            rendered_digest: &generated.rendered_digest,
        },
    )
    .unwrap_err();
    assert!(digest_mismatch.artifact_matches);
    assert!(!digest_mismatch.digest_matches);
}

#[test]
fn freshness_rejects_renderer_digest_drift_even_when_catalog_digest_matches() {
    let repo = repo_root();
    let grammar = StaticGrammar(MINI_GRAMMAR);
    let descriptors = topic_descriptors();
    let examples = StaticExamples(selected_examples(&descriptors, "x\n"));
    let generated = generate_catalog_with_sources(
        &repo,
        &grammar,
        &examples,
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
    )
    .unwrap();
    let mismatch = verify_freshness_against_sources(
        &repo,
        &grammar,
        &examples,
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
        FreshnessBaseline {
            artifact: &generated.bytes,
            digest: &generated.digest,
            rendered_digest: "wrong",
        },
    )
    .unwrap_err();
    assert!(mismatch.artifact_matches);
    assert!(!mismatch.digest_matches);
    assert!(
        mismatch
            .generated_digest
            .contains(&generated.rendered_digest)
    );
}

#[test]
fn generation_rejects_renderer_size_drift_before_output_replacement() {
    let repo = repo_root();
    let descriptors = topic_descriptors();
    let source = "a".repeat(LANGUAGE_REFERENCE_RESOURCE_BYTE_LIMIT);
    let result = generate_catalog_with_sources(
        &repo,
        &StaticGrammar(MINI_GRAMMAR),
        &StaticExamples(selected_examples(&descriptors, &source)),
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
    );
    assert!(result.unwrap_err().contains("above the 262144 byte limit"));
}

#[test]
fn input_mutations_change_fresh_generation_and_fail_freshness() {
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

    let changed_grammar = StaticGrammar(mini_grammar!("Module        ::= Item* | UseDecl*\n"));
    assert_changed_and_stale(
        &repo,
        &changed_grammar,
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
        &baseline,
    );

    let mut descriptor_change = descriptors.clone();
    descriptor_change[0].summary = "Changed catalog-owned summary.";
    assert_changed_and_stale(
        &repo,
        &grammar,
        &descriptor_change,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
        &baseline,
    );

    let mut example_sources = validate_examples(&repo, &descriptors).unwrap();
    let source = example_sources
        .get_mut("check/source-surface")
        .unwrap()
        .get_mut("main.veln")
        .unwrap();
    source.push_str("\nfn changed_example_source() -> Int\n\t1\nend\n");
    let changed_examples = StaticExamples(example_sources);
    assert_changed_and_stale_with_examples(
        &repo,
        &grammar,
        &changed_examples,
        &descriptors,
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
        &baseline,
    );

    let mut moved_keywords = PUBLIC_KEYWORDS[1..].to_vec();
    let mut moved_punctuation = PUBLIC_PUNCTUATION.to_vec();
    moved_punctuation.push(PUBLIC_KEYWORDS[0]);
    moved_keywords.sort_by_key(|token| token.spelling);
    assert_changed_and_stale(
        &repo,
        &grammar,
        &descriptors,
        &moved_keywords,
        &moved_punctuation,
        &baseline,
    );
}

#[test]
fn non_authoritative_and_equivalent_input_changes_do_not_change_generation() {
    let repo = repo_root();
    let grammar = StaticGrammar(MINI_GRAMMAR);
    let baseline = generate_catalog_with_inputs(
        &repo,
        &grammar,
        &topic_descriptors(),
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
    )
    .unwrap();

    let mut reordered = topic_descriptors();
    reordered[0].keywords = &["literals", "tokens", "comments", "grammar", "lexing"];
    assert_eq!(
        generate_catalog_with_inputs(
            &repo,
            &grammar,
            &reordered,
            PUBLIC_KEYWORDS,
            PUBLIC_PUNCTUATION
        )
        .unwrap()
        .bytes,
        baseline.bytes
    );

    let development_doc_change_is_not_an_input = "docs/proposals/ignored.md";
    assert!(
        !baseline
            .bytes
            .contains(development_doc_change_is_not_an_input)
    );
    assert_eq!(catalog_digest(baseline.bytes.as_bytes()), baseline.digest);
}

#[test]
fn selected_source_only_receives_newline_normalization() {
    assert_eq!(normalize_source_text("e\u{301}\r\n"), "e\u{301}\n");
    assert_ne!(
        normalize_source_text("e\u{301}\r\n"),
        normalize_catalog_text("e\u{301}\r\n")
    );
}

#[test]
fn rejected_generation_does_not_replace_checked_outputs() {
    let repo = repo_root();
    let artifact_path = repo
        .join("tools/veln-repo-language-reference/generated/language-reference-catalog-v1.json");
    let digest_path = repo
        .join("tools/veln-repo-language-reference/generated/language-reference-catalog-v1.sha256");
    let artifact_before = fs::read_to_string(&artifact_path).unwrap();
    let digest_before = fs::read_to_string(&digest_path).unwrap();
    let mut descriptors = topic_descriptors();
    descriptors[0].id = "Bad";
    assert!(
        generate_catalog_with_inputs(
            &repo,
            &StaticGrammar(MINI_GRAMMAR),
            &descriptors,
            PUBLIC_KEYWORDS,
            PUBLIC_PUNCTUATION,
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&artifact_path).unwrap(), artifact_before);
    assert_eq!(fs::read_to_string(&digest_path).unwrap(), digest_before);
}

fn assert_changed_and_stale(
    repo: &Path,
    grammar: &impl GrammarSource,
    descriptors: &[Descriptor],
    keywords: &[veln_syntax::PublicToken],
    punctuation: &[veln_syntax::PublicToken],
    baseline: &GeneratedCatalog,
) {
    let generated =
        generate_catalog_with_inputs(repo, grammar, descriptors, keywords, punctuation).unwrap();
    assert_ne!(generated.bytes, baseline.bytes);
    assert_ne!(generated.digest, baseline.digest);
    let mismatch = verify_freshness_against(
        repo,
        grammar,
        descriptors,
        keywords,
        punctuation,
        &baseline.bytes,
        &baseline.digest,
    )
    .unwrap_err();
    assert!(!mismatch.artifact_matches);
    assert!(!mismatch.digest_matches);
}

fn assert_changed_and_stale_with_examples(
    repo: &Path,
    grammar: &impl GrammarSource,
    examples: &impl ExampleSource,
    descriptors: &[Descriptor],
    keywords: &[veln_syntax::PublicToken],
    punctuation: &[veln_syntax::PublicToken],
    baseline: &GeneratedCatalog,
) {
    let generated =
        generate_catalog_with_sources(repo, grammar, examples, descriptors, keywords, punctuation)
            .unwrap();
    assert_ne!(generated.bytes, baseline.bytes);
    assert_ne!(generated.digest, baseline.digest);
    let mismatch = verify_freshness_against_sources(
        repo,
        grammar,
        examples,
        descriptors,
        keywords,
        punctuation,
        FreshnessBaseline {
            artifact: &baseline.bytes,
            digest: &baseline.digest,
            rendered_digest: &baseline.rendered_digest,
        },
    )
    .unwrap_err();
    assert!(!mismatch.artifact_matches);
    assert!(!mismatch.digest_matches);
}
