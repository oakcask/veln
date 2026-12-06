use super::*;

mod byte_views;
mod cancellation_and_tasks;
mod collections;
mod host_io;
mod io_provider;
mod scalar_values;
mod schema_containers;
mod schema_predicates;
mod schema_recursive_values;
mod schema_validation;

fn jdk_is_unavailable() -> bool {
    Command::new("java").arg("-version").output().is_err()
        || Command::new("javac").arg("-version").output().is_err()
}

fn run_java_runtime_harness(
    name: &str,
    source_name: &str,
    source: &str,
    program: &JvmProgram,
) -> std::process::Output {
    run_java_runtime_harness_with_options(name, source_name, source, program, &[], &[])
}

fn run_java_runtime_harness_with_env(
    name: &str,
    source_name: &str,
    source: &str,
    program: &JvmProgram,
    env: &[(&str, &str)],
) -> std::process::Output {
    run_java_runtime_harness_with_options(name, source_name, source, program, env, &[])
}

fn run_java_runtime_harness_with_options(
    name: &str,
    source_name: &str,
    source: &str,
    program: &JvmProgram,
    env: &[(&str, &str)],
    jvm_args: &[&str],
) -> std::process::Output {
    run_java_runtime_harness_with_sources_and_options(
        name,
        source_name,
        source,
        program,
        &[],
        env,
        jvm_args,
    )
}

fn run_java_runtime_harness_with_sources_and_options(
    name: &str,
    source_name: &str,
    source: &str,
    program: &JvmProgram,
    additional_sources: &[(&str, &str)],
    env: &[(&str, &str)],
    jvm_args: &[&str],
) -> std::process::Output {
    let root = temp_dir(name);
    prepare_java_runtime_harness(&root, source_name, source, program, additional_sources);
    let child = java_runtime_harness_command(&root, source_name, env, jvm_args)
        .spawn()
        .expect("Java harness should run");
    let output = wait_for_test_child(child, name, std::time::Duration::from_secs(30));
    let _ = fs::remove_dir_all(&root);
    output
}

fn prepare_java_runtime_harness(
    root: &std::path::Path,
    source_name: &str,
    source: &str,
    program: &JvmProgram,
    additional_sources: &[(&str, &str)],
) {
    write_jvm_program(root, program);
    for (additional_name, additional_source) in additional_sources {
        fs::write(root.join(additional_name), additional_source)
            .expect("additional Java harness source should be written");
    }
    fs::write(root.join(source_name), source).expect("Java harness should be written");
    let compiled = Command::new("javac")
        .arg(source_name)
        .current_dir(root)
        .output()
        .expect("javac should run");
    assert!(
        compiled.status.success(),
        "javac failed with status {:?}\nstdout:\n{}\nstderr:\n{}",
        compiled.status.code(),
        String::from_utf8_lossy(&compiled.stdout),
        String::from_utf8_lossy(&compiled.stderr)
    );
}

fn java_runtime_harness_command(
    root: &std::path::Path,
    source_name: &str,
    env: &[(&str, &str)],
    jvm_args: &[&str],
) -> Command {
    let class_name = source_name
        .strip_suffix(".java")
        .expect("Java harness source should end in .java");
    let mut command = Command::new("java");
    command
        .args(jvm_args)
        .arg("-cp")
        .arg(root)
        .arg(class_name)
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in env {
        command.env(key, value);
    }
    command
}

#[test]
fn generic_java_runtime_harness_does_not_stage_provider_support() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "generic-harness-without-provider-support",
        "GenericHarness.java",
        concat!(
            "public final class GenericHarness {\n",
            "  public static void main(String[] args) {\n",
            "    if (java.nio.file.Files.exists(java.nio.file.Path.of(\"IoProviderHarnessSupport.java\"))) {\n",
            "      throw new AssertionError(\"generic harness staged provider support\");\n",
            "    }\n",
            "  }\n",
            "}\n",
        ),
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
