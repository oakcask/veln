use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

fn package_layout_violations(metadata: &Value) -> Vec<String> {
    let root = Path::new(metadata["workspace_root"].as_str().unwrap());
    let members = metadata["workspace_members"].as_array().unwrap();
    let packages = metadata["packages"].as_array().unwrap();
    let mut failures = Vec::new();
    for package in packages {
        if !members.contains(&package["id"]) {
            continue;
        }
        let name = package["name"].as_str().unwrap();
        let manifest = Path::new(package["manifest_path"].as_str().unwrap())
            .strip_prefix(root)
            .expect("workspace package must have a repository-relative manifest");
        let under_tools = manifest.starts_with("tools");
        if under_tools && !name.starts_with("veln-repo-") {
            failures.push(format!(
                "{}: rename package {name} to veln-repo-*; tools/ owns repository maintenance, while other veln-* names identify toolchain components",
                manifest.display()
            ));
        } else if name.starts_with("veln-repo-") && !under_tools {
            failures.push(format!(
                "{}: move package {name} under tools/; veln-repo-* packages own repository maintenance rather than toolchain components",
                manifest.display()
            ));
        }
    }
    failures.sort();
    failures
}

fn metadata_fixture(packages: &[(&str, &str)]) -> Value {
    let root = std::env::temp_dir().join("veln-package-layout");
    json!({
        "workspace_root": root,
        "workspace_members": packages.iter().map(|(name, _)| name).collect::<Vec<_>>(),
        "packages": packages.iter().map(|(name, manifest)| json!({
            "id": name,
            "name": name,
            "manifest_path": root.join(manifest),
        })).collect::<Vec<_>>(),
    })
}

#[test]
fn package_layout_accepts_toolchain_and_repository_owners() {
    let metadata = metadata_fixture(&[
        ("veln-cli", "crates/veln-cli/Cargo.toml"),
        ("veln-repo-check", "tools/check/Cargo.toml"),
    ]);
    assert!(package_layout_violations(&metadata).is_empty());
}

#[test]
fn package_layout_rejects_misnamed_and_misplaced_repository_packages() {
    let metadata = metadata_fixture(&[
        ("veln-check", "tools/check/Cargo.toml"),
        ("veln-repo-check", "crates/check/Cargo.toml"),
        ("veln-repo-other", "toolshed/check/Cargo.toml"),
    ]);
    let failures = package_layout_violations(&metadata);
    assert_eq!(failures.len(), 3);
    assert!(failures[0].contains("move package veln-repo-check under tools/"));
    assert!(failures[1].contains("rename package veln-check to veln-repo-*"));
    assert!(failures[2].contains("move package veln-repo-other under tools/"));
}

#[test]
fn package_layout_ignores_non_workspace_dependencies() {
    let mut metadata = metadata_fixture(&[("veln-repo-external", "vendor/check/Cargo.toml")]);
    metadata["workspace_members"] = json!([]);
    assert!(package_layout_violations(&metadata).is_empty());
}

#[test]
fn package_layout_checks_current_workspace() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .output()
        .expect("Cargo metadata must run to check workspace package ownership");
    assert!(
        output.status.success(),
        "Cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata = serde_json::from_slice(&output.stdout).expect("Cargo metadata must be JSON");
    let failures = package_layout_violations(&metadata);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
