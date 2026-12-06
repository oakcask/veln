use super::*;

pub(super) fn checked_documented_workspace_server(workspace: &TempWorkspace) -> Server {
    write_documented_workspace(workspace);
    let mut server = initialized_server(workspace);

    let before = search(&mut server, json!({"query": "depfixture"}));
    assert!(
        before["structuredContent"]["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|result| !result["uri"]
                .as_str()
                .unwrap()
                .starts_with("veln-doc:///package/example%2Fdep/"))
    );

    let check = server.check_project_tool(&json!({"project":"."}));
    assert_eq!(check["isError"], false, "{check:#}");

    server
}

pub(super) fn write_documented_workspace(workspace: &TempWorkspace) {
    workspace.write(
        "veln.toml",
        "[dependencies.\"example/dep\"]\npath = \"vendor/dep\"\n",
    );
    workspace.write(
        "main.veln",
        "use api from \"example/dep\"\n\nfn main() -> Int\n  api::answer()\nend\n",
    );
    write_dependency(workspace, "stable catalog text");
}

pub(super) fn write_dependency(workspace: &TempWorkspace, doc_line: &str) {
    write_workspace_with_named_dependency(
        workspace,
        "example/dep",
        "Transport dependency documentation.",
        "protocol, depfixture",
        "api",
        doc_line,
    );
}

pub(super) fn write_workspace_with_named_dependency(
    workspace: &TempWorkspace,
    identity: &str,
    description: &str,
    keywords: &str,
    module_name: &str,
    doc_line: &str,
) {
    workspace.write(
        "vendor/dep/veln.toml",
        &format!(
            concat!(
                "[package]\n",
                "name = \"{}\"\n",
                "description = \"{}\"\n",
                "keywords = \"{}\"\n\n",
                "[lib]\n",
                "exports = [\"{}.veln\"]\n",
            ),
            identity, description, keywords, module_name
        ),
    );
    workspace.write(
        &format!("vendor/dep/{module_name}.veln"),
        &format!(
            "## Module {module_name} handles packet transport.\n\npub fn byte() -> Int\n  1\nend\n\n## {doc_line}\npub fn answer() -> Int\n  1\nend\n"
        ),
    );
}

pub(super) fn write_workspace_with_failed_dependency_documentation(workspace: &TempWorkspace) {
    workspace.write(
        "veln.toml",
        "[dependencies.\"example/dep\"]\npath = \"vendor/dep\"\n",
    );
    workspace.write(
        "main.veln",
        "use api from \"example/dep\"\n\nfn main() -> Int\n  api::answer()\nend\n",
    );
    workspace.write(
        "vendor/dep/veln.toml",
        "[package]\nname = \"example/dep\"\n\n[lib]\nexports = [\"api.veln\"]\n",
    );
    workspace.write(
        "vendor/dep/api.veln",
        concat!(
            "## Missing schema {@schema DiagnosticOnlyToken}.\n",
            "pub fn answer() -> Int\n",
            "  1\n",
            "end\n",
        ),
    );
}
