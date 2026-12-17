use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use serde_json::Value;

#[derive(Debug, Clone)]
pub struct WorkspacePackage {
    pub name: String,
    pub directory: String,
    pub dependencies: BTreeSet<String>,
}

#[derive(Debug, PartialEq)]
pub struct PackageSelection {
    pub reasons: BTreeMap<String, String>,
    pub full_reason: Option<String>,
}

pub fn workspace_packages(metadata: &Value) -> Result<Vec<WorkspacePackage>, String> {
    let root = Path::new(
        metadata["workspace_root"]
            .as_str()
            .ok_or("missing workspace root")?,
    );
    let members = metadata["workspace_members"]
        .as_array()
        .ok_or("missing workspace members")?;
    let packages = metadata["packages"].as_array().ok_or("missing packages")?;
    let mut selected = Vec::new();
    for source in packages
        .iter()
        .filter(|package| members.contains(&package["id"]))
    {
        selected.push((workspace_member(root, source)?, source));
    }
    if selected.is_empty() || selected.len() != members.len() {
        return Err("Cargo metadata must describe every workspace member".to_owned());
    }
    let owners: BTreeMap<_, _> = selected
        .iter()
        .map(|(member, _)| (root.join(&member.directory), member.name.clone()))
        .collect();
    let mut result = Vec::with_capacity(selected.len());
    for (mut member, source) in selected {
        // Include normal, build, dev, optional and target-specific edges. Over-selection
        // is preferable to losing a consumer when CI features or platforms change.
        member.dependencies = source["dependencies"]
            .as_array()
            .ok_or("missing package dependencies")?
            .iter()
            .filter_map(|dependency| dependency["path"].as_str())
            .filter_map(|path| owners.get(Path::new(path)).cloned())
            .collect();
        result.push(member);
    }
    result.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(result)
}

fn workspace_member(root: &Path, source: &Value) -> Result<WorkspacePackage, &'static str> {
    let name = source["name"].as_str().ok_or("missing package name")?;
    // Names are also transported as whitespace-separated Cargo arguments.
    if name.is_empty()
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    {
        return Err("workspace package names must be safe Cargo package identifiers");
    }
    let manifest = Path::new(
        source["manifest_path"]
            .as_str()
            .ok_or("missing manifest path")?,
    );
    let directory = manifest
        .parent()
        .and_then(|p| p.strip_prefix(root).ok())
        .and_then(Path::to_str)
        .ok_or("package must be inside the workspace")?
        .replace('\\', "/");
    Ok(WorkspacePackage {
        name: name.to_owned(),
        directory,
        dependencies: BTreeSet::new(),
    })
}

pub fn select_packages(
    packages: &[WorkspacePackage],
    changes: Result<&[String], &str>,
) -> PackageSelection {
    let full = |reason: &str| PackageSelection {
        reasons: packages
            .iter()
            .map(|p| (p.name.clone(), reason.to_owned()))
            .collect(),
        full_reason: Some(reason.to_owned()),
    };
    let changes = match changes {
        Ok(changes) => changes,
        Err(reason) => return full(reason),
    };
    let mut reasons = BTreeMap::new();
    for path in changes {
        match rust_input_scope(path) {
            RustInputScope::Ignored => continue,
            RustInputScope::Workspace(reason) => return full(&format!("{reason}: {path}")),
            RustInputScope::Package => {}
        }
        let owner = packages
            .iter()
            .filter(|p| path.starts_with(&format!("{}/", p.directory)))
            .max_by_key(|p| p.directory.len());
        let Some(owner) = owner else {
            return full(&format!(
                "unclassified input changed: {path}; review its consumers before narrowing selection"
            ));
        };
        reasons
            .entry(owner.name.clone())
            .or_insert_with(|| format!("{path} → {}", owner.name));
    }
    let mut reverse: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for package in packages {
        for dependency in &package.dependencies {
            reverse.entry(dependency).or_default().push(&package.name);
        }
    }
    let mut queue: VecDeque<_> = reasons.keys().cloned().collect();
    while let Some(changed) = queue.pop_front() {
        for consumer in reverse.get(changed.as_str()).into_iter().flatten() {
            if !reasons.contains_key(*consumer) {
                reasons.insert(
                    (*consumer).to_owned(),
                    format!("{} → {consumer}", reasons[&changed]),
                );
                queue.push_back((*consumer).to_owned());
            }
        }
    }
    PackageSelection {
        reasons,
        full_reason: None,
    }
}

enum RustInputScope {
    Ignored,
    Workspace(&'static str),
    Package,
}

fn rust_input_scope(path: &str) -> RustInputScope {
    use RustInputScope::*;

    // A GitHub-owned file is a Rust CI input only if the Rust workflow consumes
    // it, regardless of its basename (for example, a helper's Cargo.toml).
    if path.starts_with(".github/") {
        return if is_rust_test_ci_input(path) {
            Workspace("shared build or CI input changed")
        } else {
            Ignored
        };
    }
    if Path::new(path)
        .file_name()
        .is_some_and(|name| name == "Cargo.toml")
        || matches!(path, "Cargo.lock" | "rust-toolchain.toml")
        || [".config/", "scripts/", "workflow-scripts/"]
            .iter()
            .any(|directory| path.starts_with(directory))
    {
        return Workspace("shared build or CI input changed");
    }
    // Shared examples and executable specs are inputs outside Cargo's graph.
    if path.starts_with("docs/") && path.ends_with(".md") {
        return Ignored;
    }
    if ["examples/", "docs/", "tests/"]
        .iter()
        .any(|directory| path.starts_with(directory))
    {
        return Workspace("shared specification or fixture changed");
    }
    Package
}

fn is_rust_test_ci_input(path: &str) -> bool {
    // Keep the transitive local-action inputs of test--rust.yaml here, including
    // helpers added beside their manifests. Revisit this list when its uses change.
    path == ".github/workflows/test--rust.yaml"
        || [
            ".github/actions/nextest/",
            ".github/actions/cargo-workflow-scripts/",
            ".github/actions/cargo-dependencies/",
            ".github/actions/setup-jdk/",
            ".github/actions/cached-cargo-tool/",
        ]
        .iter()
        .any(|directory| path.starts_with(directory))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn graph() -> Vec<WorkspacePackage> {
        [
            ("core", "crates/core", &[][..]),
            ("front", "crates/front", &["core"][..]),
            ("cli", "crates/cli", &["front"][..]),
            ("other", "crates/other", &[][..]),
            (
                "veln-repo-workflow-scripts",
                "tools/veln-repo-workflow-scripts",
                &[][..],
            ),
        ]
        .into_iter()
        .map(|(name, directory, deps)| WorkspacePackage {
            name: name.to_owned(),
            directory: directory.to_owned(),
            dependencies: deps.iter().map(|s| (*s).to_owned()).collect(),
        })
        .collect()
    }

    #[test]
    fn selection_includes_reverse_consumers_and_preserves_change_reasons() {
        for (name, paths, expected) in [
            ("leaf", vec!["crates/cli/src/main.rs"], vec!["cli"]),
            (
                "workflow tool entrypoint regression",
                vec!["tools/veln-repo-workflow-scripts/src/main.rs"],
                vec!["veln-repo-workflow-scripts"],
            ),
            (
                "workflow tool selection logic",
                vec!["tools/veln-repo-workflow-scripts/src/affected_packages.rs"],
                vec!["veln-repo-workflow-scripts"],
            ),
            (
                "workflow tool and compiler source",
                vec![
                    "tools/veln-repo-workflow-scripts/src/main.rs",
                    "crates/front/src/lib.rs",
                ],
                vec!["cli", "front", "veln-repo-workflow-scripts"],
            ),
            (
                "distributed KVS workflow regression",
                vec![".github/workflows/test--distributed-kvs-example.yaml"],
                vec![],
            ),
            (
                "order desk workflow",
                vec![".github/workflows/test--order-desk-example.yaml"],
                vec![],
            ),
            (
                "lint workflow and action",
                vec![
                    ".github/workflows/lint--rust.yaml",
                    ".github/actions/clippy/action.yaml",
                ],
                vec![],
            ),
            (
                "GitHub metadata",
                vec![".github/pull_request_template.md"],
                vec![],
            ),
            (
                "workflow before compiler source",
                vec![
                    ".github/workflows/test--distributed-kvs-example.yaml",
                    "crates/front/src/lib.rs",
                ],
                vec!["cli", "front"],
            ),
            (
                "workflow after tool source",
                vec![
                    "tools/veln-repo-workflow-scripts/src/affected_packages.rs",
                    ".github/workflows/test--order-desk-example.yaml",
                ],
                vec!["veln-repo-workflow-scripts"],
            ),
            (
                "Cargo manifest owned by an unrelated action does not expand Rust scope",
                vec![
                    ".github/actions/nextest-other/helper/Cargo.toml",
                    "crates/front/src/lib.rs",
                ],
                vec!["cli", "front"],
            ),
            (
                "unrelated action sharing a Rust action prefix",
                vec![".github/actions/nextest-other/action.yaml"],
                vec![],
            ),
            (
                "transitive",
                vec!["crates/core/src/lib.rs"],
                vec!["cli", "core", "front"],
            ),
            (
                "deleted source",
                vec!["crates/front/src/deleted.rs"],
                vec!["cli", "front"],
            ),
            (
                "move across owners",
                vec!["crates/front/old.rs", "crates/other/new.rs"],
                vec!["cli", "front", "other"],
            ),
            (
                "non-Rust resource",
                vec!["crates/front/schema.json"],
                vec!["cli", "front"],
            ),
            ("empty", vec![], vec![]),
            (
                "proposal-only PR regression",
                vec![
                    "docs/proposals/README.md",
                    "docs/proposals/integer-zero-divisors.md",
                ],
                vec![],
            ),
            (
                "reference prose",
                vec!["docs/reference/unit-test-design.md"],
                vec![],
            ),
            (
                "specification prose",
                vec!["docs/specification/types.md"],
                vec![],
            ),
            (
                "prose beside executable specification",
                vec!["docs/specification/typing/README.md"],
                vec![],
            ),
            (
                "prose before source",
                vec!["docs/proposals/README.md", "crates/front/src/lib.rs"],
                vec!["cli", "front"],
            ),
            (
                "prose after source",
                vec!["crates/front/src/lib.rs", "docs/proposals/README.md"],
                vec!["cli", "front"],
            ),
        ] {
            let paths = paths.into_iter().map(str::to_owned).collect::<Vec<_>>();
            let selection = select_packages(&graph(), Ok(&paths));
            assert_eq!(
                selection
                    .reasons
                    .keys()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                expected,
                "{name}"
            );
            assert_eq!(selection.full_reason, None, "{name}");
            for reason in selection.reasons.values() {
                assert!(
                    paths.iter().any(|path| reason.starts_with(path)),
                    "{name}: {reason}"
                );
            }
        }
    }

    #[test]
    fn ambiguous_inputs_and_missing_diffs_select_every_package() {
        for path in [
            "Cargo.lock",
            "Cargo.toml",
            "crates/deleted/Cargo.toml",
            ".config/nextest.toml",
            ".github/workflows/test--rust.yaml",
            ".github/actions/nextest/action.yaml",
            ".github/actions/cargo-workflow-scripts/action.yaml",
            ".github/actions/cargo-dependencies/action.yaml",
            ".github/actions/setup-jdk/action.yaml",
            ".github/actions/cached-cargo-tool/action.yaml",
            ".github/actions/nextest/helper.sh",
            ".github/actions/nextest/helper/Cargo.toml",
            "workflow-scripts/run-nextest.sh",
            "tools/veln-repo-workflow-scripts/Cargo.toml",
            "scripts/ci-run",
            "examples/specification/case/main.veln",
            "docs/specification/grammar.pl",
            "docs/specification/typing/typing-executable.pl",
            "docs/specification/source-surface-fixtures/accepted/paired-defer.veln",
            "docs/unknown-resource",
            "docs/reference.md/data.json",
            "tests/fixture",
            "unknown/resource",
        ] {
            let selection = select_packages(&graph(), Ok(&[path.to_owned()]));
            assert_eq!(selection.reasons.len(), graph().len(), "{path}");
            assert!(selection.full_reason.unwrap().contains(path), "{path}");
        }
        assert_eq!(
            select_packages(&graph(), Err("diff unavailable"))
                .reasons
                .len(),
            graph().len()
        );
    }

    #[test]
    fn metadata_tracks_renamed_optional_build_dev_and_target_dependencies_by_path() {
        let root = std::env::temp_dir().join("veln-selection-metadata");
        let mut packages = ["core", "front", "cli", "other"].map(|name| json!({
            "id": format!("member#{name}"), "name": name, "manifest_path": root.join(format!("crates/{name}/Cargo.toml")),
            "dependencies": if name == "core" { vec![] } else { vec![json!({
                "name": "core", "rename": "alias", "path": root.join("crates/core"),
                "kind": match name { "front" => "build", "cli" => "dev", _ => "normal" },
                "optional": true, "target": "cfg(unix)"
            })] }
        })).to_vec();
        // A record with the same display name but a non-member ID must not
        // supply a member's edges, even if it appears before the member.
        packages.insert(
            0,
            json!({"id": "external#front", "name": "front", "dependencies": []}),
        );
        let metadata = json!({"workspace_root": root, "workspace_members": ["member#core", "member#front", "member#cli", "member#other"], "packages": packages});
        let parsed = workspace_packages(&metadata).unwrap();
        assert_eq!(
            select_packages(&parsed, Ok(&["crates/core/lib.rs".to_owned()]))
                .reasons
                .into_keys()
                .collect::<Vec<_>>(),
            ["cli", "core", "front", "other"]
        );
        assert!(workspace_packages(&json!({})).is_err());
    }
}
