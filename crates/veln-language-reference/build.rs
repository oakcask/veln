#[path = "src/generation.rs"]
mod generation;

fn main() {
    use std::{env, fs, path::PathBuf};
    let package = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("package directory"));
    let repository = package.parent().unwrap().parent().unwrap();
    println!("cargo::rerun-if-changed=src");
    println!("cargo::rerun-if-changed=build.rs");
    for input in [
        "docs/specification/source-surface-executable.pl",
        "docs/specification/executable-spec-source.pl",
        "docs/specification/source-surface-grammar-export.pl",
        "docs/specification/typing",
        "examples/specification",
    ] {
        println!(
            "cargo::rerun-if-changed={}",
            repository.join(input).display()
        );
    }
    let generated = generation::generate_checked_catalog(repository)
        .unwrap_or_else(|error| panic!("generate language reference before building MCP: {error}"));
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("build output directory"));
    for (name, text) in [
        ("catalog.json", generated.bytes),
        ("catalog.sha256", generated.digest),
        ("markdown.sha256", generated.rendered_digest),
    ] {
        fs::write(output.join(name), text).expect("write generated language reference");
    }
}
