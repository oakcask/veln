use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let root = super::tests::temporary_directory(name);
        fs::create_dir(root.join("scripts")).unwrap();
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        fs::copy(
            repository.join("scripts/ci-run"),
            root.join("scripts/ci-run"),
        )
        .unwrap();
        // Inspect the environment at the guard boundary without running Cargo
        // or imposing process limits on the test harness itself.
        fs::write(root.join("scripts/agent-run"), "exec \"$@\"\n").unwrap();
        Self(root)
    }

    fn command(&self) -> Command {
        let mut command = Command::new("bash");
        command.current_dir(&self.0).arg("scripts/ci-run");
        command
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn stdout(output: &Output) -> &str {
    assert!(output.status.success(), "{output:?}");
    std::str::from_utf8(&output.stdout).unwrap()
}

#[test]
fn ci_runner_bounds_cargo_concurrency_without_relaxing_process_limits() {
    let fixture = Fixture::new("ci-run-limits");
    for inherited_jobs in [None, Some(""), Some("16")] {
        let mut command = fixture.command();
        command.env_remove("CARGO_BUILD_JOBS");
        if let Some(jobs) = inherited_jobs {
            command.env("CARGO_BUILD_JOBS", jobs);
        }
        let output = command
            .args([
                "bash",
                "-c",
                "printf '%s\\n' \"$CARGO_BUILD_JOBS\" \"$VELN_AGENT_TIMEOUT\" \"$VELN_AGENT_MEMORY_MB\" \"$VELN_AGENT_JAVA_OPTIONS\"",
            ])
            .output()
            .unwrap();
        assert_eq!(
            stdout(&output),
            "2\n540s\n4096\n-XX:+PerfDisableSharedMem -Xmx256m -XX:ActiveProcessorCount=2\n",
            "inherited Cargo concurrency: {inherited_jobs:?}"
        );
    }
}

#[test]
fn ci_runner_preserves_arguments_and_exit_status() {
    let fixture = Fixture::new("ci-run-command");
    let output = fixture
        .command()
        .args([
            "bash",
            "-c",
            "printf '<%s>\\n' \"$@\"; exit 23",
            "probe",
            "two words",
            "*",
            "--literal",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(23));
    assert_eq!(
        std::str::from_utf8(&output.stdout).unwrap(),
        "<two words>\n<*>\n<--literal>\n"
    );
}

#[test]
fn ci_runner_rejects_a_missing_command_before_entering_the_guard() {
    let fixture = Fixture::new("ci-run-usage");
    let output = fixture.command().output().unwrap();
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    assert!(
        std::str::from_utf8(&output.stderr)
            .unwrap()
            .contains("usage:")
    );
}
