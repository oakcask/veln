use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;
use veln_source::SourceFile;
use veln_syntax::{PUBLIC_FIXED_SPELLING_TOKENS, PUBLIC_KEYWORDS, PUBLIC_PUNCTUATION, lex};

#[path = "descriptors.rs"]
mod descriptors;
#[path = "examples.rs"]
mod examples;
#[path = "grammar.rs"]
mod grammar;
#[cfg(not(test))]
#[path = "markdown.rs"]
mod markdown;
#[cfg(test)]
use crate::markdown;

use descriptors::Descriptor;
#[cfg(test)]
use descriptors::ExampleSelection;
pub use examples::{ExampleSource, RepositoryExampleSource};
pub use grammar::{RuleSource, SwiplRuleSource};
#[cfg(test)]
use markdown::LANGUAGE_REFERENCE_RESOURCE_BYTE_LIMIT;
use markdown::{render_language_reference, rendered_language_reference_digest};

use descriptors::topic_descriptors;
#[cfg(test)]
use examples::validate_examples;
use grammar::{GrammarProduction, parse_grammar};

pub const SCHEMA_VERSION: u64 = 1;
pub const GENERATOR_CONTRACT_VERSION: u64 = 3;
#[cfg(not(test))]
#[path = "digest.rs"]
mod digest;
#[cfg(test)]
use crate::digest;
#[cfg(test)]
use crate::{
    CHECKED_ARTIFACT, checked_catalog_bytes, checked_catalog_digest, checked_rendered_digest,
    render_checked_language_reference, verify_checked_digest,
};
use digest::catalog_digest;
#[cfg(not(test))]
use digest::{RENDERED_DIGEST_DOMAIN, hex_lower};
#[cfg(test)]
const SPEC_CONTRACT: &str =
    include_str!("../../../examples/specification/language-reference/catalog-contract-v1.json");

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GeneratedCatalog {
    pub bytes: String,
    pub digest: String,
    pub rendered_digest: String,
}

pub fn generate_checked_catalog(repo_root: &Path) -> Result<GeneratedCatalog, String> {
    generate_catalog(repo_root, &SwiplRuleSource)
}

pub fn generate_catalog(
    repo_root: &Path,
    rule_source: &impl RuleSource,
) -> Result<GeneratedCatalog, String> {
    generate_catalog_with_inputs(
        repo_root,
        rule_source,
        &topic_descriptors(),
        PUBLIC_KEYWORDS,
        PUBLIC_PUNCTUATION,
    )
}

pub fn generate_catalog_with_inputs(
    repo_root: &Path,
    rule_source: &impl RuleSource,
    descriptors: &[Descriptor],
    keywords: &[veln_syntax::PublicToken],
    punctuation: &[veln_syntax::PublicToken],
) -> Result<GeneratedCatalog, String> {
    generate_catalog_with_sources(
        repo_root,
        rule_source,
        &RepositoryExampleSource,
        descriptors,
        keywords,
        punctuation,
    )
}

pub fn generate_catalog_with_sources(
    repo_root: &Path,
    rule_source: &impl RuleSource,
    example_source: &impl ExampleSource,
    descriptors: &[Descriptor],
    keywords: &[veln_syntax::PublicToken],
    punctuation: &[veln_syntax::PublicToken],
) -> Result<GeneratedCatalog, String> {
    let repo_root = repo_root.canonicalize().map_err(|error| {
        format!("select a readable repository root before generating the language-reference catalog: {error}")
    })?;
    let grammar_text = rule_source.complete_grammar(&repo_root)?;
    let grammar = parse_grammar(&grammar_text)?;
    validate_descriptors(descriptors, &grammar)?;
    let examples = example_source.selected_examples(&repo_root, descriptors)?;
    validate_token_projection(keywords, punctuation)?;

    let catalog = catalog_value(
        descriptors,
        &grammar_text,
        &rule_source.typing_rules(&repo_root)?,
        &grammar,
        &examples,
        keywords,
        punctuation,
    )?;
    let bytes = canonical_json(&catalog)?;
    let digest = catalog_digest(bytes.as_bytes());
    let rendered = render_language_reference(&bytes, &digest)?;
    let rendered_digest = rendered_language_reference_digest(&rendered);
    Ok(GeneratedCatalog {
        bytes,
        digest,
        rendered_digest,
    })
}

fn catalog_value(
    descriptors: &[Descriptor],
    complete_grammar: &str,
    typing_rules: &str,
    grammar: &[GrammarProduction],
    examples: &BTreeMap<String, BTreeMap<String, String>>,
    keywords: &[veln_syntax::PublicToken],
    punctuation: &[veln_syntax::PublicToken],
) -> Result<Value, String> {
    let grammar_index = grammar
        .iter()
        .map(|production| (production.name.as_str(), production))
        .collect::<BTreeMap<_, _>>();
    let topics = descriptors
        .iter()
        .map(|descriptor| {
            let selected_grammar = descriptor
                .grammar
                .iter()
                .map(|name| {
                    let production = grammar_index
                        .get(name)
                        .expect("descriptor grammar was validated");
                    json!({
                        "name": production.name,
                        "text": production.lines.join("\n"),
                    })
                })
                .collect::<Vec<_>>();
            let selected_examples = descriptor
                .examples
                .iter()
                .map(|example| {
                    let files = examples
                        .get(example.case)
                        .expect("example case was validated");
                    let displayed_files = example
                        .files
                        .iter()
                        .map(|file| {
                            json!({
                                "path": normalize_catalog_text(file),
                                "source": files.get(*file).expect("example file was validated"),
                            })
                        })
                        .collect::<Vec<_>>();
                    json!({
                        "case": normalize_catalog_text(example.case),
                        "display_name": normalize_catalog_text(example.display_name),
                        "files": displayed_files,
                    })
                })
                .collect::<Vec<_>>();
            let mut body = normalize_lines(descriptor.body);
            if descriptor.id == "types-inference-constructors" {
                body.push(typing_rules.to_owned());
            }
            json!({
                "body": body,
                "examples": selected_examples,
                "grammar": selected_grammar,
                "id": normalize_catalog_text(descriptor.id),
                "keywords": normalized_set(descriptor.keywords),
                "related": normalized_set(descriptor.related),
                "summary": normalize_catalog_text(descriptor.summary),
                "title": normalize_catalog_text(descriptor.title),
            })
        })
        .collect::<Vec<_>>();

    Ok(json!({
        "generator_contract_version": GENERATOR_CONTRACT_VERSION,
        "grammar": {
            "complete": normalize_source_text(complete_grammar),
        },
        "public_tokens": {
            "keywords": token_values(keywords),
            "punctuation": token_values(punctuation),
        },
        "schema_version": SCHEMA_VERSION,
        "topics": topics,
    }))
}

fn token_values(tokens: &[veln_syntax::PublicToken]) -> Vec<Value> {
    let mut values = tokens
        .iter()
        .map(|token| {
            json!({
                "kind": format!("{:?}", token.kind),
                "spelling": token.spelling,
            })
        })
        .collect::<Vec<_>>();
    values.sort_by(|left, right| {
        left["spelling"]
            .as_str()
            .unwrap()
            .cmp(right["spelling"].as_str().unwrap())
    });
    values
}

fn validate_descriptors(
    descriptors: &[Descriptor],
    grammar: &[GrammarProduction],
) -> Result<(), String> {
    let grammar_names = grammar
        .iter()
        .map(|production| production.name.as_str())
        .collect::<BTreeSet<_>>();
    let mut ids = BTreeSet::new();
    for descriptor in descriptors {
        validate_descriptor_identity(descriptor, &mut ids)?;
        validate_descriptor_metadata(descriptor)?;
        validate_descriptor_grammar(descriptor, &grammar_names)?;
        validate_descriptor_examples(descriptor)?;
    }
    validate_descriptor_relations(descriptors, &ids)
}

fn validate_descriptor_identity<'a>(
    descriptor: &'a Descriptor,
    ids: &mut BTreeSet<&'a str>,
) -> Result<(), String> {
    if !valid_identifier(descriptor.id) {
        return Err(format!(
            "topic identifiers must be lowercase ASCII identifiers: {}",
            descriptor.id
        ));
    }
    if !ids.insert(descriptor.id) {
        return Err(format!("duplicate topic identifier `{}`", descriptor.id));
    }
    Ok(())
}

fn validate_descriptor_metadata(descriptor: &Descriptor) -> Result<(), String> {
    reject_empty(descriptor.id, "title", descriptor.title)?;
    reject_empty(descriptor.id, "summary", descriptor.summary)?;
    reject_empty_set(descriptor.id, "keywords", descriptor.keywords)?;
    reject_empty_set(descriptor.id, "body", descriptor.body)?;
    reject_empty_set(descriptor.id, "grammar", descriptor.grammar)?;
    reject_duplicate_normalized_set(descriptor.id, "keywords", descriptor.keywords)?;
    reject_duplicate_normalized_set(descriptor.id, "related", descriptor.related)?;
    reject_duplicate_normalized_set(descriptor.id, "grammar", descriptor.grammar)
}

fn validate_descriptor_grammar(
    descriptor: &Descriptor,
    grammar_names: &BTreeSet<&str>,
) -> Result<(), String> {
    for name in descriptor.grammar {
        if !grammar_names.contains(name) {
            return Err(format!(
                "topic `{}` selects unknown grammar production `{name}`",
                descriptor.id
            ));
        }
    }
    Ok(())
}

fn validate_descriptor_examples(descriptor: &Descriptor) -> Result<(), String> {
    for example in descriptor.examples {
        reject_empty(descriptor.id, "example display_name", example.display_name)?;
        reject_empty(descriptor.id, "example case", example.case)?;
        reject_repository_relative(descriptor.id, "example case", example.case)?;
        reject_empty_set(descriptor.id, "example files", example.files)?;
        reject_duplicate_normalized_set(descriptor.id, "example files", example.files)?;
        for file in example.files {
            reject_repository_relative(descriptor.id, "example file", file)?;
        }
    }
    Ok(())
}

fn validate_descriptor_relations(
    descriptors: &[Descriptor],
    ids: &BTreeSet<&str>,
) -> Result<(), String> {
    for descriptor in descriptors {
        for related in descriptor.related {
            if *related == descriptor.id {
                return Err(format!(
                    "topic `{}` must not relate to itself",
                    descriptor.id
                ));
            }
            if !ids.contains(related) {
                return Err(format!(
                    "topic `{}` relates to unknown topic `{related}`",
                    descriptor.id
                ));
            }
        }
    }
    Ok(())
}

fn validate_token_projection(
    keywords: &[veln_syntax::PublicToken],
    punctuation: &[veln_syntax::PublicToken],
) -> Result<(), String> {
    reject_duplicate_tokens("public keyword", keywords)?;
    reject_duplicate_tokens("public punctuation", punctuation)?;
    let records = keywords
        .iter()
        .chain(punctuation.iter())
        .map(|token| ((format!("{:?}", token.kind), token.spelling), token))
        .collect::<BTreeMap<_, _>>();
    for token in PUBLIC_FIXED_SPELLING_TOKENS {
        if !records.contains_key(&(format!("{:?}", token.kind), token.spelling)) {
            return Err(format!(
                "public fixed-spelling token `{}` ({:?}) is missing from the catalog projection",
                token.spelling, token.kind
            ));
        }
    }
    for token in keywords {
        let source = SourceFile::new("tokens.veln", token.spelling.to_string());
        let first = lex(&source).tokens[0].kind;
        if first != token.kind {
            return Err(format!(
                "public keyword `{}` projects {:?} but the lexer recognized {:?}",
                token.spelling, token.kind, first
            ));
        }
    }
    for token in punctuation {
        let source = SourceFile::new("tokens.veln", token.spelling.to_string());
        let first = lex(&source).tokens[0].kind;
        if first != token.kind {
            return Err(format!(
                "public punctuation `{}` projects {:?} but the lexer recognized {:?}",
                token.spelling, token.kind, first
            ));
        }
    }
    Ok(())
}

fn canonical_json(value: &Value) -> Result<String, String> {
    let mut out = serde_json::to_string(value)
        .map_err(|error| format!("serialize canonical schema-v1 catalog JSON: {error}"))?;
    out.push('\n');
    Ok(out)
}

fn normalized_set(values: &[&str]) -> Vec<String> {
    let mut values = values
        .iter()
        .map(|value| normalize_catalog_text(value))
        .collect::<Vec<_>>();
    values.sort();
    values
}

fn normalize_lines(values: &[&str]) -> Vec<String> {
    values
        .iter()
        .map(|value| normalize_catalog_text(value))
        .collect()
}

fn normalize_catalog_text(text: &str) -> String {
    normalize_source_text(text).nfc().collect()
}

fn normalize_source_text(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if text.ends_with('\n') {
        text
    } else {
        format!("{text}\n").trim_end_matches('\n').to_string()
    }
}

fn reject_empty(topic: &str, field: &str, value: &str) -> Result<(), String> {
    if normalize_catalog_text(value).trim().is_empty() {
        Err(format!(
            "topic `{topic}` has empty required field `{field}`"
        ))
    } else {
        Ok(())
    }
}

fn reject_empty_set(topic: &str, field: &str, values: &[&str]) -> Result<(), String> {
    if values.is_empty() {
        Err(format!("topic `{topic}` has empty required set `{field}`"))
    } else {
        for value in values {
            reject_empty(topic, field, value)?;
        }
        Ok(())
    }
}

fn reject_duplicate_normalized_set(
    topic: &str,
    field: &str,
    values: &[&str],
) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for value in values {
        let normalized = normalize_catalog_text(value);
        if !seen.insert(normalized.clone()) {
            return Err(format!(
                "topic `{topic}` repeats normalized `{field}` value `{normalized}`"
            ));
        }
    }
    Ok(())
}

fn reject_repository_relative(topic: &str, field: &str, value: &str) -> Result<(), String> {
    let path = Path::new(value);
    if repository_relative(path) {
        Ok(())
    } else {
        Err(format!(
            "topic `{topic}` has non-repository-relative `{field}` value `{value}`"
        ))
    }
}

fn reject_duplicate_tokens(label: &str, tokens: &[veln_syntax::PublicToken]) -> Result<(), String> {
    let mut spellings = BTreeSet::new();
    let mut kinds = BTreeSet::new();
    for token in tokens {
        if !spellings.insert(token.spelling) {
            return Err(format!(
                "{label} records repeat spelling `{}`",
                token.spelling
            ));
        }
        if !kinds.insert(format!("{:?}", token.kind)) {
            return Err(format!("{label} records repeat kind `{:?}`", token.kind));
        }
    }
    Ok(())
}

fn valid_identifier(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
        && id.chars().next().is_some_and(|ch| ch.is_ascii_lowercase())
        && id.chars().last().is_some_and(|ch| ch.is_ascii_lowercase())
}

#[cfg(test)]
fn slash_path(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn repository_relative(path: &Path) -> bool {
    !path.is_absolute()
        && path.components().all(|component| {
            !matches!(
                component,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
