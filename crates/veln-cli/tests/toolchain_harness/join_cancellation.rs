use super::*;

const TOOL_DIR: &str = ".veln-join-boundary";
const COMPLETION_MARKER: &str = "join-boundary-complete";

#[test]
fn http2_service_abrupt_join_cleanup_json_cancelled_at_rethrow() {
    run_cancelled_at_rethrow("http2-service-abrupt-join-cleanup-json");
}

#[test]
fn http2_client_service_abrupt_reuse_cleanup_json_cancelled_at_rethrow() {
    run_cancelled_at_rethrow("http2-client-service-abrupt-reuse-cleanup-json");
}

#[test]
fn http2_service_abrupt_join_cleanup_json_cancelled_during_close() {
    run_with_join_handshake(
        "http2-service-abrupt-join-cleanup-json",
        "cancel-during-close",
        "cancel_main",
    );
}

#[test]
fn http2_service_cancelled_while_waiting_for_worker() {
    run_with_join_handshake(
        "http2-service-join-wait-cancellation-json",
        "cancel-waiter",
        "main",
    );
}

#[test]
fn http2_service_abrupt_join_observer_json_after_worker_failure() {
    // Reuse the plain CLI case, but finish publishing the worker's identical
    // failure before the observer joins the shared task. Only this variant
    // forces the JVM ordering that used to make exception identity ambiguous.
    run_with_join_handshake(
        "http2-service-abrupt-join-observer-json",
        "observer",
        "main",
    );
}

fn run_cancelled_at_rethrow(case: &str) {
    // The same JVM unwind and CLI diagnostic assertions must hold after the
    // worker failure has been selected for propagation, even under cancellation.
    run_with_join_handshake(case, "cancel", "cancel_main");
}

fn run_with_join_handshake(case: &str, variant: &str, jdi_entry: &str) {
    runtime_generated_inventory_barrier();
    let case_dir = toolchain_case_path(&format!("../../examples/specification/run/{case}"));
    run_case_with_setup(
        &case_dir,
        guard_generated_or_synthetic_case,
        |invocation, project| {
            let [run, json, entry, ..] = invocation.command.as_mut_slice() else {
                panic!("{case}: expected `run --json main` in the manifest command");
            };
            assert_eq!(
                (run.as_str(), json.as_str(), entry.as_str()),
                ("run", "--json", "main"),
                "{case}: the JDI variant must start from the case's `run --json main` command"
            );
            *entry = jdi_entry.to_string();
            install_jdi_launcher(project, variant);
        },
        |context, root| {
            fs::remove_file(root.join(TOOL_DIR).join(COMPLETION_MARKER)).unwrap_or_else(|error| {
                panic!(
                    "{}: no JDI {variant} handshake recorded ({error}); check the JVM output and join gate",
                    context.label()
                )
            });
        },
    );
}

fn install_jdi_launcher(project: &mut TestProject, variant: &str) {
    let tool_dir = project.root.join(TOOL_DIR);
    fs::create_dir(&tool_dir).expect("JDI fixture tool directory should be created");
    let real_java = find_host_tool("java")
        .expect("host JDK should be available")
        .canonicalize()
        .expect("host Java launcher should resolve");
    install_real_tool(&tool_dir, "real-java", &real_java);
    fs::write(
        tool_dir.join("JoinBoundaryLauncher.java"),
        include_str!("JoinBoundaryLauncher.java"),
    )
    .expect("JDI launcher source should be copied");
    let wrapper = tool_dir.join("java");
    fs::write(
        &wrapper,
        format!(
            r#"#!/bin/sh
set -eu
tools=${{0%/*}}
java="$tools/real-java"
if [ "$#" = 1 ] && [ "$1" = -version ]; then exec "$java" "$@"; fi
exec "$java" --add-modules jdk.jdi "$tools/JoinBoundaryLauncher.java" "$java" "$tools/{COMPLETION_MARKER}" "{variant}" "$@"
"#
        ),
    )
    .expect("JDI launcher wrapper should be written");
    fs::set_permissions(wrapper, fs::Permissions::from_mode(0o755))
        .expect("JDI launcher wrapper should be executable");
    project.tool_path = Some(tool_dir);
}
