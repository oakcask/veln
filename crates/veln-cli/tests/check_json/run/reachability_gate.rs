use super::*;

#[test]
fn run_blocks_callsite_references_before_jdk_execution() {
    let project = TestProject::new("run-callsite-entry-runtime-boundary");
    project.write(
        "main.veln",
        concat!(
            "pub fn main() -> SourceLocation callsite\n",
            "  callsite\n",
            "end\n",
        ),
    );

    let output = project.run_with_path(&["main", "main.veln"], "");

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &[
            "main.veln:1:33: error[core.callsite_entry_unsupported]: run entry `main` cannot require call-site context",
            "note: A run entry has no Veln call expression from which to construct the hidden location.",
        ],
    );
    assert!(!stderr(&output).contains("panicked"), "{}", stderr(&output));
    assert!(
        !stderr(&output).contains("java` was not found"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn run_json_reports_callsite_entry_gate_details() {
    let project = TestProject::new("run-json-callsite-entry-boundary");
    project.write(
        "main.veln",
        concat!(
            "pub fn main() -> SourceLocation callsite\n",
            "  callsite\n",
            "end\n",
        ),
    );

    let output = project.run(&["--json", "main", "main.veln"]);
    let stdout = stdout(&output);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    assert_contains_all(
        stdout,
        &[
            "\"schema_version\":1",
            "\"status\":\"error\"",
            "\"id\":\"core.callsite_entry_unsupported\"",
            "\"details\":{\"phase\":\"core_lowering\",\"entry\":\"main\",\"boundary\":\"run_entry\"}",
            "\"related\":[{\"kind\":\"runtime_support\",\"message\":\"A run entry has no Veln call expression from which to construct the hidden location.\"}]",
        ],
    );
}

#[test]
fn run_blocks_callsite_aware_contract_calls_before_jdk_execution() {
    let project = TestProject::new("run-callsite-contract-call-boundary");
    project.write(
        "main.veln",
        concat!(
            "fn located() -> Bool callsite\n",
            "  callsite.start_line > 0\n",
            "end\n",
            "pub fn main() -> ()\n",
            "require located()\n",
            "  ()\n",
            "end\n",
        ),
    );

    let output = project.run_with_path(&["main", "main.veln"], "");

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &[
            "main.veln:5:9: error[core.callsite_contract_call_unsupported]: contract in an ordinary function has no call-site context to pass to `located`",
            "note: Only a call-site-aware enclosing function has hidden context that its contract can forward.",
        ],
    );
    assert!(
        !stderr(&output).contains("NoSuchMethodError"),
        "{}",
        stderr(&output)
    );
    assert!(!stderr(&output).contains("panicked"), "{}", stderr(&output));
    assert!(
        !stderr(&output).contains("java` was not found"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn run_json_reports_callsite_contract_call_gate_details() {
    let project = TestProject::new("run-json-callsite-contract-call-boundary");
    project.write(
        "main.veln",
        concat!(
            "fn located() -> Bool callsite\n",
            "  callsite.start_line > 0\n",
            "end\n",
            "pub fn main() -> ()\n",
            "require located()\n",
            "  ()\n",
            "end\n",
        ),
    );

    let output = project.run(&["--json", "main", "main.veln"]);
    let stdout = stdout(&output);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    assert_contains_all(
        stdout,
        &[
            "\"schema_version\":1",
            "\"status\":\"error\"",
            "\"id\":\"core.callsite_contract_call_unsupported\"",
            "\"details\":{\"phase\":\"core_lowering\"",
            "\"reason\":\"callsite_contract_call_unsupported\"",
            "\"callee\":\"located\"",
            "\"related\":[{\"kind\":\"runtime_support\",\"message\":\"Only a call-site-aware enclosing function has hidden context that its contract can forward.\"}]",
        ],
    );
}

#[test]
fn run_blocks_reachable_holes_before_jdk_execution() {
    let project = TestProject::new("run-hole");
    project.write(
        "main.veln",
        "pub fn main() -> Result<(), AppError>\n  _\nend\npub type AppError\n  pub AppError\nend\n",
    );

    let output = project.run(&["main", "main.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &[
            "hint[hole.unfilled]: hole requires a `Result<(), AppError>` value",
            "veln: run blocked: checked program is not executable",
        ],
    );
}

#[test]
fn run_blocks_holes_reachable_through_function_values_before_jdk_execution() {
    let project = TestProject::new("run-function-value-hole");
    project.write(
        "main.veln",
        concat!(
            "pub fn main() -> Vec<String>\n",
            "  vec_map([1], stringify)\n",
            "end\n",
            "fn stringify(value: Int) -> String\n",
            "  _\n",
            "end\n",
        ),
    );

    let output = project.run(&["main", "main.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &[
            "hint[hole.unfilled]: hole requires a `String` value",
            "veln: run blocked: checked program is not executable",
        ],
    );
}

#[test]
fn run_blocks_holes_reachable_through_qualified_function_values_before_jdk_execution() {
    let project = TestProject::new("run-qualified-function-value-hole");
    project.write(
        "app/text.veln",
        concat!("pub fn stringify(value: Int) -> String\n", "  _\n", "end\n",),
    );
    project.write(
        "app/main.veln",
        concat!(
            "use app::text\n",
            "pub fn main() -> Vec<String>\n",
            "  vec_map([1], app::text::stringify)\n",
            "end\n",
        ),
    );

    let output = project.run(&["main", "app/main.veln", "app/text.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &[
            "hint[hole.unfilled]: hole requires a `String` value",
            "veln: run blocked: checked program is not executable",
        ],
    );
}

#[test]
fn run_blocks_holes_reachable_through_opaque_function_value_calls_before_jdk_execution() {
    let project = TestProject::new("run-opaque-function-value-hole");
    project.write(
        "main.veln",
        concat!(
            "fn invoke(job: fn() -> Bool) -> Bool\n",
            "  job()\n",
            "end\n",
            "fn ready() -> Bool\n",
            "  true\n",
            "end\n",
            "fn risky() -> Bool\n",
            "  _\n",
            "end\n",
            "pub fn main() -> Bool\n",
            "  invoke(ready)\n",
            "end\n",
        ),
    );

    let output = project.run(&["main", "main.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &[
            "hint[hole.unfilled]: hole requires a `Bool` value",
            "veln: run blocked: checked program is not executable",
        ],
    );
}

#[test]
fn run_blocks_holes_reachable_through_opaque_local_function_value_calls_before_jdk_execution() {
    let project = TestProject::new("run-opaque-local-function-value-hole");
    project.write(
        "main.veln",
        concat!(
            "fn invoke() -> Bool\n",
            "  let job: fn() -> Bool = ready\n",
            "  job()\n",
            "end\n",
            "fn ready() -> Bool\n",
            "  true\n",
            "end\n",
            "fn risky() -> Bool\n",
            "  _\n",
            "end\n",
            "pub fn main() -> Bool\n",
            "  invoke()\n",
            "end\n",
        ),
    );

    let output = project.run(&["main", "main.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &[
            "hint[hole.unfilled]: hole requires a `Bool` value",
            "veln: run blocked: checked program is not executable",
        ],
    );
}

#[test]
fn run_blocks_holes_reachable_through_contract_helpers_before_jdk_execution() {
    let project = TestProject::new("run-contract-helper-hole");
    project.write(
        "main.veln",
        concat!(
            "fn positive(value: Int) -> Bool\n",
            "  _\n",
            "end\n",
            "pub fn main() -> output: Int\n",
            "  ensure positive(output)\n",
            "  1\n",
            "end\n",
        ),
    );

    let output = project.run(&["main", "main.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &[
            "hint[hole.unfilled]: hole requires a `Bool` value",
            "veln: run blocked: checked program is not executable",
        ],
    );
}

#[test]
fn run_blocks_holes_reachable_through_contract_function_values_before_jdk_execution() {
    let project = TestProject::new("run-contract-function-value-hole");
    project.write(
        "main.veln",
        concat!(
            "fn accepts(job: fn() -> Bool) -> Bool\n",
            "  job()\n",
            "end\n",
            "fn ready() -> Bool\n",
            "  _\n",
            "end\n",
            "pub fn main() -> ()\n",
            "  require accepts(ready)\n",
            "  ()\n",
            "end\n",
        ),
    );

    let output = project.run(&["main", "main.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &[
            "hint[hole.unfilled]: hole requires a `Bool` value",
            "veln: run blocked: checked program is not executable",
        ],
    );
}

#[test]
fn run_blocks_holes_reachable_through_imported_calls_before_jdk_execution() {
    let project = TestProject::new("run-imported-call-hole");
    project.write(
        "app/util.veln",
        concat!("pub fn value() -> Int\n", "  _\n", "end\n",),
    );
    project.write(
        "app/main.veln",
        concat!(
            "use app::util\n",
            "pub fn main() -> Int\n",
            "  app::util::value()\n",
            "end\n",
        ),
    );

    let output = project.run(&["main", "app/main.veln", "app/util.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &[
            "hint[hole.unfilled]: hole requires a `Int` value",
            "veln: run blocked: checked program is not executable",
        ],
    );
}

#[test]
fn run_reports_parse_diagnostics_before_semantic_analysis() {
    let project = TestProject::new("run-parse-diagnostics");
    project.write("main.veln", "fn main() -> ()\n  @\nend\n");

    let output = project.run(&["main", "main.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &["main.veln:2:3: error[parse.invalid_token]: invalid token in expression"],
    );
}

#[test]
fn run_reports_semantic_diagnostics_before_lowering() {
    let project = TestProject::new("run-semantic-diagnostics");
    project.write("main.veln", "pub fn main() -> Int\n  \"no\"\nend\n");

    let output = project.run(&["main", "main.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr(&output),
        &["main.veln:2:3: error[type.mismatch]: expected `Int`, but found `String`"],
    );
}

#[test]
fn run_explicit_project_root_reports_semantic_diagnostics_before_jdk_execution() {
    let project = TestProject::new("run-project-root-semantic-diagnostics");
    project.write("main.veln", "pub fn main() -> Int\n  \"no\"\nend\n");

    let output = project.run_with_path(&["main", "."], "");
    let stderr = stderr(&output);

    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr,
        &["main.veln:2:3: error[type.mismatch]: expected `Int`, but found `String`"],
    );
    assert!(!stderr.contains("java` was not found"), "{stderr}");
}

#[test]
fn run_rejects_invalid_remainder_contract_before_jdk_execution() {
    let project = TestProject::new("run-invalid-remainder-contract");
    project.write(
        "main.veln",
        concat!(
            "fn checked(flag: Bool) -> Int\n",
            "require (-flag) % 2 == 0\n",
            "  0\n",
            "end\n",
            "pub fn main() -> Int\n",
            "  checked(true)\n",
            "end\n",
        ),
    );

    let output = project.run_with_path(&["main", "main.veln"], "");
    let stderr = stderr(&output);

    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr,
        &["error[type.mismatch]: expected `Int`, but found `Bool`"],
    );
    assert!(!stderr.contains("java` was not found"), "{stderr}");
    assert!(!stderr.contains("ClassCastException"), "{stderr}");
}

#[test]
fn run_ignores_unreachable_semantic_diagnostics() {
    let project = TestProject::new("run-unreachable-semantic-diagnostics");
    project.write(
        "main.veln",
        concat!(
            "pub fn main() -> ()\n",
            "  ()\n",
            "end\n",
            "fn later() -> Int\n",
            "  \"no\"\n",
            "end\n",
        ),
    );

    let output = project.run_with_path(&["main", "main.veln"], "");
    let stderr = stderr(&output);

    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr,
        &["veln: `java` was not found; install JDK 25 or newer to use `veln run`"],
    );
    assert!(
        !stderr.contains("type.mismatch"),
        "unreachable diagnostic should not block run: {stderr}"
    );
}

#[test]
fn run_rejects_unreachable_generic_and_function_variance_failures() {
    let project = TestProject::new("run-unreachable-variance-diagnostics");
    project.write(
        "main.veln",
        concat!(
            "type State\n",
            "  Ready\n",
            "  Closed\n",
            "end\n",
            "type Producer<T>\n",
            "  Produced(T)\n",
            "end\n",
            "pub fn main() -> ()\n",
            "  ()\n",
            "end\n",
            "fn ready(value: State::Ready) -> Int\n",
            "  1\n",
            "end\n",
            "fn rejected(value: Producer<State>) -> Producer<State::Ready>\n",
            "  let callback: fn(State) -> Int = ready\n",
            "  value\n",
            "end\n",
        ),
    );

    let output = project.run_with_path(&["main", "main.veln"], "");
    let stderr = stderr(&output);

    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr,
        &[
            "expected `fn(State) -> Int`, but found `fn(State::Ready) -> Int`",
            "expected `Producer<State::Ready>`, but found `Producer<State>`",
        ],
    );
    assert!(!stderr.contains("java` was not found"), "{stderr}");
}

#[test]
fn run_rejects_unreachable_function_effect_set_failure() {
    let project = TestProject::new("run-unreachable-effect-set-diagnostic");
    project.write(
        "main.veln",
        concat!(
            "pub fn main() -> ()\n",
            "  ()\n",
            "end\n",
            "fn effectful() -> () effects [stdio]\n",
            "  stdio::println(\"forbidden\")\n",
            "end\n",
            "fn rejected() -> ()\n",
            "  let pure: fn() -> () = effectful\n",
            "end\n",
        ),
    );

    let output = project.run_with_path(&["main", "main.veln"], "");
    let stderr = stderr(&output);

    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr,
        &["Nested type comparison failed at effect set (expected type accepts actual type)."],
    );
    assert!(!stderr.contains("java` was not found"), "{stderr}");
    assert!(!stderr.contains("forbidden"), "{stderr}");
}

#[test]
fn run_ignores_function_shadowed_by_local_binding() {
    let project = TestProject::new("run-local-shadowed-function");
    project.write(
        "main.veln",
        concat!(
            "fn helper() -> Int\n",
            "  _\n",
            "end\n",
            "pub fn main() -> Int\n",
            "  let helper = 1\n",
            "  helper\n",
            "end\n",
        ),
    );

    let output = project.run_with_path(&["main", "main.veln"], "");
    let stderr = stderr(&output);

    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stdout(&output), "");
    assert_contains_all(
        stderr,
        &["veln: `java` was not found; install JDK 25 or newer to use `veln run`"],
    );
    assert!(
        !stderr.contains("hole.unfilled"),
        "shadowed function should not be reachable: {stderr}"
    );
}

#[test]
fn run_does_not_block_unreachable_holes_when_jdk_is_available() {
    if !jdk_is_available() {
        return;
    }

    let project = TestProject::new("run-unreachable-hole");
    project.write(
        "main.veln",
        concat!(
            "pub fn main() -> () effects [stdio]\n",
            "  stdio::println(\"ran\")\n",
            "  ()\n",
            "end\n",
            "fn later() -> ()\n",
            "  _\n",
            "end\n",
        ),
    );

    let output = project.run(&["main", "main.veln"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "ran\n");
    assert_eq!(stderr(&output), "");
}
