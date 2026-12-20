use super::*;
use veln_ast::BinaryOp;

#[test]
fn folded_scalars_execute_with_full_width_integer_results() {
    let ir = lower_to_ir(concat!(
        "pub fn main() -> () effects [stdio]\n",
        "  stdio::println(int_to_string(1 + 2 * 3))\n",
        "  stdio::println(int_to_string(9223372036854775807 + 1))\n",
        "  stdio::println(int_to_string(-(9223372036854775807 + 1)))\n",
        "  stdio::println(int_to_string(-7 / 3))\n",
        "  stdio::println(int_to_string(-7 % 3))\n",
        "  stdio::println(int_to_string((9223372036854775807 + 1) / -1))\n",
        "  stdio::println(int_to_string((9223372036854775807 + 1) % -1))\n",
        "  stdio::println(int_to_string(-1 >>> 63))\n",
        "  stdio::println(int_to_string(~0))\n",
        "  if (1 + 2 == 3) and not false\n",
        "    stdio::println(\"true\")\n",
        "  else\n",
        "    stdio::println(\"false\")\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("constant-folding-results", &program, &[])
    else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "7\n",
            "-9223372036854775808\n",
            "-9223372036854775808\n",
            "-2\n",
            "-1\n",
            "-9223372036854775808\n",
            "0\n",
            "1\n",
            "-1\n",
            "true\n",
        )
    );
}

#[test]
fn folded_bitwise_not_method_omits_runtime_helper() {
    if Command::new("javap").arg("-version").output().is_err() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> Int\n  ~0\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let root = temp_dir("constant-folding-bitwise-not-javap");
    write_jvm_program(&root, &program);
    let output = Command::new("javap")
        .arg("-c")
        .arg("-p")
        .arg("-classpath")
        .arg(&root)
        .arg("VelnProgram")
        .output()
        .expect("javap should run");
    let _ = fs::remove_dir_all(&root);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let instructions = String::from_utf8_lossy(&output.stdout);
    assert!(instructions.contains("long -1l"), "{instructions}");
    assert!(
        !instructions.contains("VelnRuntime.bitwiseNot"),
        "{instructions}"
    );
}

#[test]
fn folded_method_materializes_minimum_int_without_operator_helpers() {
    if Command::new("javap").arg("-version").output().is_err() {
        return;
    }
    let ir = lower_to_ir(concat!(
        "pub fn main() -> Int\n",
        "  -(1 + 9223372036854775807)\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let root = temp_dir("constant-folding-javap");
    write_jvm_program(&root, &program);
    let output = Command::new("javap")
        .arg("-c")
        .arg("-p")
        .arg("-classpath")
        .arg(&root)
        .arg("VelnProgram")
        .output()
        .expect("javap should run");
    let _ = fs::remove_dir_all(&root);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let instructions = String::from_utf8_lossy(&output.stdout);
    assert!(
        instructions.contains("long -9223372036854775808l"),
        "{instructions}"
    );
    for helper in ["VelnRuntime.add", "VelnRuntime.negate"] {
        assert!(!instructions.contains(helper), "{helper}: {instructions}");
    }
}

#[test]
fn dynamic_parent_retains_only_its_runtime_operator_helper() {
    if Command::new("javap").arg("-version").output().is_err() {
        return;
    }
    let ir = lower_to_ir("pub fn main(x: Int) -> Int\n  x + (2 * 3)\nend\n");
    let program = generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int]);
    let root = temp_dir("constant-folding-dynamic-javap");
    write_jvm_program(&root, &program);
    let output = Command::new("javap")
        .arg("-c")
        .arg("-p")
        .arg("-classpath")
        .arg(&root)
        .arg("VelnProgram")
        .output()
        .expect("javap should run");
    let _ = fs::remove_dir_all(&root);

    assert!(output.status.success());
    let instructions = String::from_utf8_lossy(&output.stdout);
    assert!(instructions.contains("VelnRuntime.add"), "{instructions}");
    assert!(instructions.contains("long 6l"), "{instructions}");
    assert!(
        !instructions.contains("VelnRuntime.multiply"),
        "{instructions}"
    );
}

#[test]
fn module_initializer_retains_operator_while_function_body_folds() {
    if Command::new("javap").arg("-version").output().is_err() {
        return;
    }
    let ir = lower_to_ir(concat!(
        "let stored: Int = -3\n",
        "pub fn main() -> Int\n",
        "  -3\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let module_part = program
        .classes
        .iter()
        .find(|class| class.path.contains("$ModuleValues0$Value0Part"))
        .expect("module initializer part class");
    let module_part_name = module_part
        .path
        .strip_suffix(".class")
        .expect("class path suffix");
    let root = temp_dir("constant-folding-module-boundary-javap");
    write_jvm_program(&root, &program);

    let module_instructions = javap_instructions(&root, module_part_name);
    let function_instructions = javap_instructions(&root, "VelnProgram");
    let _ = fs::remove_dir_all(&root);

    assert!(
        module_instructions.contains("VelnRuntime.moduleValueNegate"),
        "{module_instructions}"
    );
    assert!(
        function_instructions.contains("long -3l"),
        "{function_instructions}"
    );
    assert!(
        !function_instructions.contains("VelnRuntime.negate"),
        "{function_instructions}"
    );
}

fn javap_instructions(root: &std::path::Path, class_name: &str) -> String {
    let output = Command::new("javap")
        .arg("-c")
        .arg("-p")
        .arg("-classpath")
        .arg(root)
        .arg(class_name)
        .output()
        .expect("javap should inspect generated instructions");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("javap output should be UTF-8")
}

#[test]
fn excluded_float_and_aggregate_equality_operations_retain_runtime_helpers() {
    if Command::new("javap").arg("-version").output().is_err() {
        return;
    }
    for (name, source, helper) in [
        (
            "float",
            "pub fn main() -> Float\n  1.0 + 2.0\nend\n",
            "VelnRuntime.floatAdd",
        ),
        (
            "aggregate-equality",
            "pub fn main() -> Bool\n  Some(1) == Some(1)\nend\n",
            "VelnRuntime.equal",
        ),
    ] {
        let ir = lower_to_ir(source);
        let program = generate_classfiles_with_entry(&ir, "main");
        let root = temp_dir(&format!("constant-folding-excluded-{name}"));
        write_jvm_program(&root, &program);
        let output = Command::new("javap")
            .arg("-c")
            .arg("-p")
            .arg("-classpath")
            .arg(&root)
            .arg("VelnProgram")
            .output()
            .expect("javap should run");
        let _ = fs::remove_dir_all(&root);
        assert!(output.status.success(), "{name}");
        let instructions = String::from_utf8_lossy(&output.stdout);
        assert!(instructions.contains(helper), "{name}: {instructions}");
    }
}

#[test]
fn residual_zero_remainder_preserves_output_cleanup_and_source_context() {
    let mut ir = lower_to_ir(concat!(
        "pub fn main() -> Int effects [stdio]\n",
        "  defer\n",
        "    stdio::println(\"cleanup\")\n",
        "  end\n",
        "  stdio::println(\"before\")\n",
        "  let x = 7\n",
        "  let result = x % (2 - 1)\n",
        "  stdio::println(\"after\")\n",
        "  result\n",
        "end\n",
    ));
    let IrStmtKind::Let { value, .. } = &mut ir.functions[0].body[3].kind else {
        panic!("fixture should bind the remainder");
    };
    inject_immediate_zero_divisor(value, BinaryOp::Remainder);
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("constant-folding-remainder-failure", &program, &[])
    else {
        return;
    };

    assert!(!output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "before\ncleanup\n");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        stderr.lines().collect::<Vec<_>>(),
        [
            "main.veln:7:20: error[runtime.remainder_by_zero]: remainder divisor is zero",
            "  note: main.veln:7:16: Remainder operation is here.",
        ]
    );
}

#[test]
fn dynamic_operands_execute_exactly_once_on_success() {
    for (name, expression) in [
        ("multiply", "0 * observe_int()"),
        ("and", "false and observe_bool()"),
        ("or", "true or observe_bool()"),
    ] {
        let source = format!(
            concat!(
                "fn observe_int() -> Int effects [stdio]\n",
                "  stdio::println(\"called\")\n",
                "  7\n",
                "end\n",
                "fn observe_bool() -> Bool effects [stdio]\n",
                "  stdio::println(\"called\")\n",
                "  true\n",
                "end\n",
                "pub fn main() -> () effects [stdio]\n",
                "  let _ = {}\n",
                "  stdio::println(\"done\")\n",
                "end\n",
            ),
            expression
        );
        let ir = lower_to_ir(&source);
        let program = generate_classfiles_with_entry(&ir, "main");
        let Some(output) = run_jvm_program_when_java_is_available(
            &format!("constant-folding-dynamic-once-{name}"),
            &program,
            &[],
        ) else {
            return;
        };
        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "called\ndone\n",
            "{name}"
        );
    }
}

#[test]
fn dynamic_operand_failures_preserve_call_and_failure_ordering() {
    for (name, expression) in [
        ("multiply", "0 * fail_int()"),
        ("and", "false and fail_bool()"),
        ("or", "true or fail_bool()"),
    ] {
        let source = format!(
            concat!(
                "fn fail_int() -> Int effects [stdio]\n",
                "  stdio::println(\"called\")\n",
                "  1 << (32 + 32)\n",
                "end\n",
                "fn fail_bool() -> Bool effects [stdio]\n",
                "  stdio::println(\"called\")\n",
                "  let _ = 1 << (32 + 32)\n",
                "  false\n",
                "end\n",
                "pub fn main() -> () effects [stdio]\n",
                "  let _ = {}\n",
                "  ()\n",
                "end\n",
            ),
            expression
        );
        let ir = lower_to_ir(&source);
        let program = generate_classfiles_with_entry(&ir, "main");
        let Some(output) = run_jvm_program_when_java_is_available(
            &format!("constant-folding-dynamic-{name}"),
            &program,
            &[],
        ) else {
            return;
        };
        assert!(!output.status.success(), "{name}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "called\n",
            "{name}"
        );
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("invalid shift count 64"),
            "{name}"
        );
    }
}

#[test]
fn computed_shift_failures_retain_source_context() {
    for (name, expression, message) in [
        ("shift-negative", "1 << (1 - 2)", "invalid shift count -1"),
        ("shift-high", "1 >>> (32 + 32)", "invalid shift count 64"),
    ] {
        let ir = lower_to_ir(&format!(
            "pub fn main() -> Int effects [stdio]\n  stdio::println(\"before\")\n  {expression}\nend\n"
        ));
        let program = generate_classfiles_with_entry(&ir, "main");
        let Some(output) = run_jvm_program_when_java_is_available(
            &format!("constant-folding-{name}-failure"),
            &program,
            &[],
        ) else {
            return;
        };
        assert!(!output.status.success(), "{name}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "before\n",
            "{name}"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("main.veln:3:"), "{name}: {stderr}");
        assert!(
            stderr.contains("error[runtime.invalid_shift_count]"),
            "{name}: {stderr}"
        );
        assert!(stderr.contains(message), "{name}: {stderr}");
        assert!(stderr.contains("Operator `"), "{name}: {stderr}");
    }
}

#[test]
fn division_failure_retains_task_join_error_boundary() {
    assert_division_join_error("immediate", "  divisor / (2 - 1)", true);
    assert_division_join_error("binding", "  7 / divisor", false);
}

#[test]
fn contract_predicate_division_failure_retains_task_join_error_boundary() {
    assert_division_join_error("contract", "require 7 / divisor > 0\n  1", false);
}

fn assert_division_join_error(name: &str, body: &str, inject_zero: bool) {
    let mut ir = lower_to_ir(&format!(
        concat!(
            "fn divide(divisor: Int) -> Int\n",
            "{}\n",
            "end\n",
            "pub fn main(divisor: Int) -> () effects [concurrency, stdio]\n",
            "  let worker = task::spawn_with(divide, divisor)\n",
            "  let joined: Result<Int, JoinError> = task::join(worker)\n",
            "  match joined\n",
            "    Ok(_) => stdio::print(\"unexpected success|\")\n",
            "    Err(error) => if task::join_error_is_cancelled(error)\n",
            "      stdio::print(\"unexpected cancellation|\")\n",
            "    else\n",
            "      stdio::print(\"join error|\")\n",
            "    end\n",
            "  end\n",
            "  stdio::print(\"after|\")\n",
            "end\n",
        ),
        body,
    ));
    if inject_zero {
        let IrStmtKind::Return { value } = &mut ir.functions[0].body[0].kind else {
            panic!("worker fixture should return the quotient");
        };
        inject_immediate_zero_divisor(value, BinaryOp::Divide);
    }
    let program = generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int]);
    let Some(output) =
        run_jvm_program_when_java_is_available(&format!("division-task-{name}"), &program, &["0"])
    else {
        return;
    };

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{name}: {stderr}");
    assert!(stderr.is_empty(), "{name}: {stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "join error|after|",
        "{name}",
    );
}
