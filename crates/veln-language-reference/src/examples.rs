use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::{Descriptor, normalize_source_text};

pub trait ExampleSource {
    fn selected_examples(
        &self,
        repo_root: &Path,
        descriptors: &[Descriptor],
    ) -> Result<BTreeMap<String, BTreeMap<String, String>>, String>;
}

pub struct RepositoryExampleSource;
impl ExampleSource for RepositoryExampleSource {
    fn selected_examples(
        &self,
        repo_root: &Path,
        descriptors: &[Descriptor],
    ) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
        validate_examples(repo_root, descriptors)
    }
}

pub(crate) fn validate_examples(
    repo_root: &Path,
    descriptors: &[Descriptor],
) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    let mut examples = BTreeMap::new();
    for descriptor in descriptors {
        for example in descriptor.examples {
            let files = examples
                .entry(example.case.to_string())
                .or_insert_with(BTreeMap::new);
            for file in example.files {
                let path = repo_root
                    .join("examples/specification")
                    .join(example.case)
                    .join(file);
                let text = fs::read_to_string(&path).map_err(|error| {
                    format!(
                        "read language-reference example {}: {error}",
                        path.display()
                    )
                })?;
                files.insert(file.to_string(), normalize_source_text(&text));
            }
        }
    }
    Ok(examples)
}
