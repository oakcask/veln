use super::*;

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
    write_jvm_program(&root, program);
    for (additional_name, additional_source) in additional_sources {
        fs::write(root.join(additional_name), additional_source)
            .expect("additional Java harness source should be written");
    }
    fs::write(root.join(source_name), source).expect("Java harness should be written");
    let compiled = Command::new("javac")
        .arg(source_name)
        .current_dir(&root)
        .output()
        .expect("javac should run");
    assert!(
        compiled.status.success(),
        "javac failed with status {:?}\nstdout:\n{}\nstderr:\n{}",
        compiled.status.code(),
        String::from_utf8_lossy(&compiled.stdout),
        String::from_utf8_lossy(&compiled.stderr)
    );
    let class_name = source_name
        .strip_suffix(".java")
        .expect("Java harness source should end in .java");
    let mut command = Command::new("java");
    command
        .args(jvm_args)
        .arg("-cp")
        .arg(&root)
        .arg(class_name)
        .current_dir(&root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in env {
        command.env(key, value);
    }
    let child = command.spawn().expect("Java harness should run");
    let output = wait_for_test_child(child, name, std::time::Duration::from_secs(30));
    let _ = fs::remove_dir_all(&root);
    output
}

fn run_io_provider_runtime_harness(name: &str, source_name: &str, source: &str) {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness_with_sources_and_options(
        name,
        source_name,
        source,
        &program,
        &[(
            "IoProviderHarnessSupport.java",
            include_str!("../../test-support/IoProviderHarnessSupport.java"),
        )],
        &[],
        &[],
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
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

#[test]
fn exponent_float_expressions_retain_binary64_bits() {
    use std::fmt::Write as _;

    if jdk_is_unavailable() {
        return;
    }

    let cases = [
        ("1e3", 0x408f_4000_0000_0000_u64),
        ("1E+3", 0x408f_4000_0000_0000),
        ("1.25e2", 0x405f_4000_0000_0000),
        ("1e0", 0x3ff0_0000_0000_0000),
        ("9007199254740993e0", 0x4340_0000_0000_0000),
        ("5e-324", 0x0000_0000_0000_0001),
        ("0e9999999999999999999999999", 0x0000_0000_0000_0000),
        ("-0.0e-9999999999999999999999999", 0x8000_0000_0000_0000),
        ("1e2+3.0", 0x4059_c000_0000_0000),
        ("1.25", 0x3ff4_0000_0000_0000),
        ("0x1.8p+1", 0x4008_0000_0000_0000),
        ("0x.8P1", 0x3ff0_0000_0000_0000),
        ("0x1.p0", 0x3ff0_0000_0000_0000),
        ("0x1p-1074", 0x0000_0000_0000_0001),
        ("0x1p-1022", 0x0010_0000_0000_0000),
        ("0x1p-52", 0x3cb0_0000_0000_0000),
        ("0x1.fffffffffffffp1023", 0x7fef_ffff_ffff_ffff),
        ("0x1.00000000000008p0", 0x3ff0_0000_0000_0000),
        ("0x1.00000000000018p0", 0x3ff0_0000_0000_0002),
        ("0x1.8p-1075", 0x0000_0000_0000_0001),
        ("0x0p0", 0x0000_0000_0000_0000),
        ("-0x0p0", 0x8000_0000_0000_0000),
    ];

    let mut source = "pub fn main() -> ()\n  ()\nend\n".to_string();
    let mut harness = concat!(
        "public final class FloatLiteralBitsHarness {\n",
        "  private static void requireBits(Object value, long expected, String spelling) {\n",
        "    long actual = Double.doubleToRawLongBits((Double) value);\n",
        "    if (actual != expected) {\n",
        "      throw new AssertionError(String.format(\"%s: expected %016x, got %016x\", spelling, expected, actual));\n",
        "    }\n",
        "  }\n",
        "  public static void main(String[] args) {\n",
    )
    .to_string();
    for (index, (expression, expected_bits)) in cases.into_iter().enumerate() {
        writeln!(
            source,
            "\nfn float_case_{index}() -> Float\n  {expression}\nend"
        )
        .unwrap();
        writeln!(
            harness,
            "    requireBits(VelnProgram.fn_float_case_{index}(), 0x{expected_bits:016x}L, \"{expression}\");"
        )
        .unwrap();
    }
    harness.push_str("  }\n}\n");

    let ir = lower_to_ir(&source);
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "float-literal-bits",
        "FloatLiteralBitsHarness.java",
        &harness,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn scalar_module_values_retain_exact_bits_through_jvm_materialization() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_with_standard_modules_to_ir(concat!(
        "use num::int from \"std\"\n",
        "use num::float from \"std\"\n",
        "let forwarded_min: Float = float::min\n",
        "let nested: { max: Float, min_positive: Float } = { max: float::max, min_positive: float::min_positive }\n",
        "fn int_min_case() -> Int\n  int::min\nend\n",
        "fn int_max_case() -> Int\n  int::max\nend\n",
        "fn finite_min_case() -> Float\n  forwarded_min\nend\n",
        "fn finite_max_case() -> Float\n  nested.max\nend\n",
        "fn min_positive_normal_case() -> Float\n  float::min_positive_normal\nend\n",
        "fn min_positive_case() -> Float\n  nested.min_positive\nend\n",
        "fn epsilon_case() -> Float\n  float::epsilon\nend\n",
        "fn infinity_case() -> Float\n  float::infinity\nend\n",
        "fn neg_infinity_case() -> Float\n  float::neg_infinity\nend\n",
        "fn nan_case() -> Float\n  float::nan\nend\n",
        "pub fn main() -> ()\n",
        "  int_min_case()\n",
        "  int_max_case()\n",
        "  finite_min_case()\n",
        "  finite_max_case()\n",
        "  min_positive_normal_case()\n",
        "  min_positive_case()\n",
        "  epsilon_case()\n",
        "  infinity_case()\n",
        "  neg_infinity_case()\n",
        "  nan_case()\n",
        "  ()\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "module-value-scalar-bits",
        "ModuleValueScalarBitsHarness.java",
        concat!(
            "public final class ModuleValueScalarBitsHarness {\n",
            "  private static void requireBits(Object value, long expected) {\n",
            "    long actual = Double.doubleToRawLongBits((Double) value);\n",
            "    if (actual != expected) throw new AssertionError(Long.toHexString(actual));\n",
            "  }\n",
            "  public static void main(String[] args) {\n",
            "    if (((Long) VelnProgram.fn_int_min_case()).longValue() != Long.MIN_VALUE) throw new AssertionError();\n",
            "    if (((Long) VelnProgram.fn_int_max_case()).longValue() != Long.MAX_VALUE) throw new AssertionError();\n",
            "    requireBits(VelnProgram.fn_finite_min_case(), 0xffefffffffffffffL);\n",
            "    requireBits(VelnProgram.fn_finite_max_case(), 0x7fefffffffffffffL);\n",
            "    requireBits(VelnProgram.fn_min_positive_normal_case(), 0x0010000000000000L);\n",
            "    requireBits(VelnProgram.fn_min_positive_case(), 0x0000000000000001L);\n",
            "    requireBits(VelnProgram.fn_epsilon_case(), 0x3cb0000000000000L);\n",
            "    requireBits(VelnProgram.fn_infinity_case(), 0x7ff0000000000000L);\n",
            "    requireBits(VelnProgram.fn_neg_infinity_case(), 0xfff0000000000000L);\n",
            "    long nan = Double.doubleToRawLongBits((Double) VelnProgram.fn_nan_case());\n",
            "    if ((nan & 0x7ff8000000000000L) != 0x7ff8000000000000L) throw new AssertionError();\n",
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

#[test]
fn scalar_float_comparisons_use_primitive_binary64_semantics() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "scalar-float-comparisons",
        "ScalarFloatComparisonHarness.java",
        concat!(
            "public final class ScalarFloatComparisonHarness {\n",
            "  private static void require(boolean condition, String label) {\n",
            "    if (!condition) throw new AssertionError(label);\n",
            "  }\n",
            "  private static boolean value(Object result) {\n",
            "    return ((Boolean) result).booleanValue();\n",
            "  }\n",
            "  public static void main(String[] args) {\n",
            "    Double nan = Double.longBitsToDouble(0x7ff8000000000001L);\n",
            "    Double positiveInfinity = Double.longBitsToDouble(0x7ff0000000000000L);\n",
            "    Double negativeInfinity = Double.longBitsToDouble(0xfff0000000000000L);\n",
            "    Double finite = Double.longBitsToDouble(0x3ff8000000000000L);\n",
            "    require(!value(VelnRuntime.equal(nan, nan)), \"NaN equality\");\n",
            "    require(value(VelnRuntime.notEqual(nan, nan)), \"NaN inequality\");\n",
            "    require(!value(VelnRuntime.equal(nan, finite)), \"NaN-finite equality\");\n",
            "    require(!value(VelnRuntime.equal(finite, nan)), \"finite-NaN equality\");\n",
            "    require(value(VelnRuntime.equal(positiveInfinity, positiveInfinity)), \"positive infinity equality\");\n",
            "    require(value(VelnRuntime.equal(negativeInfinity, negativeInfinity)), \"negative infinity equality\");\n",
            "    require(value(VelnRuntime.notEqual(positiveInfinity, negativeInfinity)), \"infinity inequality\");\n",
            "    require(value(VelnRuntime.equal(Double.valueOf(0.0), Double.valueOf(-0.0))), \"signed zero equality\");\n",
            "    require(!value(VelnRuntime.notEqual(Double.valueOf(0.0), Double.valueOf(-0.0))), \"signed zero inequality\");\n",
            "    Object[] others = { nan, finite, positiveInfinity, negativeInfinity };\n",
            "    String[] names = { \"NaN\", \"finite\", \"positive infinity\", \"negative infinity\" };\n",
            "    for (int index = 0; index < others.length; index += 1) {\n",
            "      Object other = others[index];\n",
            "      require(!value(VelnRuntime.less(nan, other)), \"NaN < \" + names[index]);\n",
            "      require(!value(VelnRuntime.less(other, nan)), names[index] + \" < NaN\");\n",
            "      require(!value(VelnRuntime.lessEqual(nan, other)), \"NaN <= \" + names[index]);\n",
            "      require(!value(VelnRuntime.lessEqual(other, nan)), names[index] + \" <= NaN\");\n",
            "      require(!value(VelnRuntime.greater(nan, other)), \"NaN > \" + names[index]);\n",
            "      require(!value(VelnRuntime.greater(other, nan)), names[index] + \" > NaN\");\n",
            "      require(!value(VelnRuntime.greaterEqual(nan, other)), \"NaN >= \" + names[index]);\n",
            "      require(!value(VelnRuntime.greaterEqual(other, nan)), names[index] + \" >= NaN\");\n",
            "    }\n",
            "    require(value(VelnRuntime.less(negativeInfinity, finite)), \"negative infinity < finite\");\n",
            "    require(value(VelnRuntime.less(finite, positiveInfinity)), \"finite < positive infinity\");\n",
            "    require(value(VelnRuntime.less(negativeInfinity, positiveInfinity)), \"ordered infinities\");\n",
            "    require(value(VelnRuntime.lessEqual(positiveInfinity, positiveInfinity)), \"positive infinity <= itself\");\n",
            "    require(value(VelnRuntime.greaterEqual(negativeInfinity, negativeInfinity)), \"negative infinity >= itself\");\n",
            "    require(value(VelnRuntime.equal(Long.valueOf(7L), Long.valueOf(7L))), \"integer equality\");\n",
            "    require(!value(VelnRuntime.equal(Long.valueOf(7L), finite)), \"mixed equality\");\n",
            "    require(value(VelnRuntime.equal(java.util.List.of(nan), java.util.List.of(nan))), \"structural equality\");\n",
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

#[test]
fn io_provider_append_file_capabilities_retain_captured_handlers() {
    run_io_provider_runtime_harness(
        "io-provider-append-file-identities",
        "IoProviderAppendFileHarness.java",
        include_str!("../../test-support/IoProviderAppendFileHarness.java"),
    );
}

#[test]
fn io_provider_filesystem_tokens_retain_handlers_and_reject_closed_owners() {
    run_io_provider_runtime_harness(
        "io-provider-filesystem-identities",
        "IoProviderFilesystemHarness.java",
        include_str!("../../test-support/IoProviderFilesystemHarness.java"),
    );
}

#[test]
fn io_provider_dispatch_uses_captured_handlers_without_active_fallback() {
    run_io_provider_runtime_harness(
        "io-provider-captured-dispatch",
        "IoProviderDispatchHarness.java",
        include_str!("../../test-support/IoProviderDispatchHarness.java"),
    );
}

#[test]
fn io_provider_owner_closure_rejects_late_publication_and_restricts_release() {
    run_io_provider_runtime_harness(
        "io-provider-owner-lifecycle",
        "IoProviderOwnerLifecycleHarness.java",
        include_str!("../../test-support/IoProviderOwnerLifecycleHarness.java"),
    );
}

#[test]
fn host_filesystem_publication_is_atomic_with_slots_and_owner_closure() {
    run_io_provider_runtime_harness(
        "host-filesystem-publication",
        "HostFilesystemPublicationHarness.java",
        include_str!("../../test-support/HostFilesystemPublicationHarness.java"),
    );
}

#[test]
fn io_provider_write_file_capabilities_retain_captured_handlers() {
    run_io_provider_runtime_harness(
        "io-provider-write-file-identities",
        "IoProviderWriteFileHarness.java",
        include_str!("../../test-support/IoProviderWriteFileHarness.java"),
    );
}

#[test]
fn io_provider_update_file_validates_before_publication_and_retains_handlers() {
    run_io_provider_runtime_harness(
        "io-provider-update-file-identities",
        "IoProviderUpdateFileHarness.java",
        include_str!("../../test-support/IoProviderUpdateFileHarness.java"),
    );
}

fn run_jvm_host_filesystem_phase(
    root: &std::path::Path,
    source: &str,
    entry: &str,
    phase_name: &str,
) {
    let ir = lower_project_entry_to_ir(source, entry);
    let program = generate_classfiles_with_entry(&ir, entry);
    write_jvm_program(root, &program);
    let child = Command::new("java")
        .arg("-cp")
        .arg(root)
        .arg("VelnEntry")
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("JVM host filesystem phase should run");
    let output = wait_for_test_child(child, phase_name, std::time::Duration::from_secs(30));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn jvm_host_filesystem_extends_after_beyond_end_seek_and_preserves_failed_seek_state() {
    if jdk_is_unavailable() {
        return;
    }

    // Integration contract: a Veln program crosses the JVM rooted-host boundary,
    // while the independently seeded host file supplies the expected prefix,
    // extension length, and suffix. Java does not define the intervening gap bytes.
    let source = include_str!("../../test-support/filesystem_host_seek_beyond_end.veln");
    let root = temp_dir("filesystem-host-seek-beyond-end");
    let file = root.join("sample.bin");
    fs::write(&file, b"ABC").expect("host fixture should be seeded");

    run_jvm_host_filesystem_phase(
        &root,
        source,
        "seek_only_phase",
        "filesystem-host-seek-beyond-end-only",
    );
    assert_eq!(
        fs::read(&file).expect("host fixture should remain readable after seek"),
        b"ABC",
        "seek beyond end should not extend the host file before a write"
    );

    run_jvm_host_filesystem_phase(
        &root,
        source,
        "write_phase",
        "filesystem-host-seek-beyond-end-write",
    );

    let observed = fs::read(&file).expect("host fixture should remain readable");
    assert_eq!(
        observed.len(),
        8,
        "write should extend through the supplied suffix"
    );
    assert_eq!(
        &observed[..3],
        b"ABC",
        "write should preserve the seeded prefix"
    );
    assert_eq!(
        &observed[6..],
        b"XY",
        "write should retain the supplied suffix"
    );

    run_jvm_host_filesystem_phase(
        &root,
        source,
        "failed_seek_phase",
        "filesystem-host-failed-seek",
    );
    assert_eq!(
        fs::read(&file).expect("host fixture should remain readable after failed seek"),
        observed,
        "failed seek should preserve every file byte, including host-defined gap bytes"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn io_provider_duplex_validates_before_publication_and_retains_handlers() {
    run_io_provider_runtime_harness(
        "io-provider-duplex-identities",
        "IoProviderDuplexHarness.java",
        include_str!("../../test-support/IoProviderDuplexHarness.java"),
    );
}

#[test]
fn io_provider_atomic_state_controls_admission_cancellation_publication_and_release() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir(concat!(
        "fn atomic_state_step(remaining: Int, probe: fn() -> Int) -> Int\n",
        "  if remaining == 1\n",
        "    probe()\n",
        "  else\n",
        "    1\n",
        "  end\n",
        "end\n",
        "fn atomic_state_tail(remaining: Int, probe: fn() -> Int) -> {state: Int, result: ()}\n",
        "  if remaining == 0\n",
        "    {state: 99, result: ()}\n",
        "  else\n",
        "    atomic_state_tail(remaining - atomic_state_step(remaining, probe), probe)\n",
        "  end\n",
        "end\n",
        "pub fn main() -> ()\n",
        "  ()\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "io-provider-atomic-state",
        "AtomicStateHarness.java",
        include_str!("../../test-support/AtomicStateHarness.java"),
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn jvm_runtime_schema_refinement_validation_rejects_negative_offsets() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-schema-refinement-negative-offset",
        "SchemaRefinementNegativeOffsetHarness.java",
        r#"
public final class SchemaRefinementNegativeOffsetHarness {
    public static void main(String[] args) {
        Object value = VelnRuntime.record(
            "state",
            VelnRuntime.adt("State::Connected", new Object[] {})
        );
        Object result = VelnRuntime.validateSchemaRefinements(
            value,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(-1) }),
            "ConnectedPacket",
            VelnRuntime.list("state"),
            VelnRuntime.list(VelnRuntime.list("Connected")),
            VelnRuntime.list(VelnRuntime.list())
        );
        System.out.println(result);
    }
}
"#,
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "Err(WithReason(schema.validation_offset_invalid, ByteOffset(-1), /ConnectedPacket, offset=-1; expected a non-negative ByteOffset))\n"
    );
}

#[test]
fn jvm_runtime_schema_refinement_validation_preserves_record_identity_on_success() {
    if jdk_is_unavailable() {
        eprintln!("skipping schema refinement identity verification because a JDK is unavailable");
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-schema-refinement-success-identity",
        "SchemaRefinementSuccessIdentityHarness.java",
        r#"
public final class SchemaRefinementSuccessIdentityHarness {
    public static void main(String[] args) {
        Object state = VelnRuntime.adt("State::Connected", new Object[] {});
        Object child = VelnRuntime.record("a/b~c", state);
        Object value = VelnRuntime.record("child", child);
        Object suppliedChild = VelnRuntime.recordField(value, "child");
        Object suppliedState = VelnRuntime.recordField(suppliedChild, "a/b~c");
        Object result = VelnRuntime.validateSchemaRefinements(
            value,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(7) }),
            "Parent/Schema~",
            VelnRuntime.list("child"),
            VelnRuntime.list(VelnRuntime.list()),
            VelnRuntime.list(VelnRuntime.list(
                VelnRuntime.list("a/b~c"),
                VelnRuntime.list(VelnRuntime.list("Connected")),
                VelnRuntime.list(VelnRuntime.list())
            ))
        );
        if (VelnRuntime.unwrapOk(result) != value) {
            throw new AssertionError("validation rebuilt the supplied record");
        }
        if (VelnRuntime.recordField(value, "child") != suppliedChild
                || VelnRuntime.recordField(suppliedChild, "a/b~c") != suppliedState) {
            throw new AssertionError("validation rebuilt the supplied payload");
        }
        Object rejected = VelnRuntime.validateSchemaRefinements(
            VelnRuntime.record(
                "child",
                VelnRuntime.record(
                    "a/b~c",
                    VelnRuntime.adt("State::Closed", new Object[] {})
                ),
                "later",
                VelnRuntime.adt("State::Closed", new Object[] {})
            ),
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(31) }),
            "Parent/Schema~",
            VelnRuntime.list("child", "later"),
            VelnRuntime.list(VelnRuntime.list(), VelnRuntime.list("Connected")),
            VelnRuntime.list(
                VelnRuntime.list(
                    VelnRuntime.list("a/b~c"),
                    VelnRuntime.list(VelnRuntime.list("Connected")),
                    VelnRuntime.list(VelnRuntime.list())
                ),
                VelnRuntime.list()
            )
        );
        System.out.println("validation preserved record identity");
        System.out.println(rejected);
    }
}
"#,
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "validation preserved record identity\n",
            "Err(WithReason(schema.variant_refinement_mismatch, ",
            "ByteOffset(31), /Parent~1Schema~0/child/a~1b~0c, ",
            "actual variant `Closed`; expected one of `Connected`))\n"
        )
    );
}

#[test]
fn jvm_runtime_schema_predicates_follow_source_precedence_and_contain_division_failure() {
    if jdk_is_unavailable() {
        eprintln!("skipping schema predicate verification because a JDK is unavailable");
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-schema-predicate-precedence",
        "SchemaPredicatePrecedenceHarness.java",
        r#"
public final class SchemaPredicatePrecedenceHarness {
    private static Object validate(long value, String fieldPredicate, String validation) {
        return VelnRuntime.validateSchemaRefinementAndPredicates(
            VelnRuntime.record("value", Long.valueOf(value)),
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(19) }),
            "Packet",
            VelnRuntime.list("record", VelnRuntime.list()),
            java.util.Arrays.asList(
                "Packet",
                VelnRuntime.list("value"),
                VelnRuntime.list(fieldPredicate),
                validation,
                VelnRuntime.list("")
            )
        );
    }

    private static Object validateFlag(boolean flag) {
        return VelnRuntime.validateSchemaRefinementAndPredicates(
            VelnRuntime.record("flag", Boolean.valueOf(flag)),
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(19) }),
            "Flagged",
            VelnRuntime.list("record", VelnRuntime.list()),
            java.util.Arrays.asList(
                "Flagged",
                VelnRuntime.list("flag"),
                VelnRuntime.list("flag"),
                "",
                VelnRuntime.list("")
            )
        );
    }

    public static void main(String[] args) {
        System.out.println(validate(
            1,
            "(value & 1) == 1",
            "value << 1 == 2 and 1 < 2 == true"
        ));
        System.out.println(validate(2, "(value & 1) == 1", ""));
        System.out.println(validate(2, "value & 1 == 1", ""));
        System.out.println(validate(0, "10 / value > 0", ""));
        System.out.println(validateFlag(true));
        System.out.println(validateFlag(false));
    }
}
"#,
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout,
        concat!(
            "Ok({value=1})\n",
            "Err(WithReason(schema.validation_failed, ByteOffset(19), /Packet/value, ",
            "predicate `(value & 1) == 1` failed; supplied_values=value=2))\n",
            "Err(WithReason(schema.validation_failed, ByteOffset(19), /Packet/value, ",
            "predicate `value & 1 == 1` evaluation failed: schema predicate operator `&` ",
            "expects Int operands; supplied_values=value=2))\n",
            "Err(WithReason(schema.validation_failed, ByteOffset(19), /Packet/value, ",
            "predicate `10 / value > 0` evaluation failed: schema predicate division by zero; ",
            "supplied_values=value=0))\n",
            "Ok({flag=true})\n",
            "Err(WithReason(schema.validation_failed, ByteOffset(19), /Flagged/flag, ",
            "predicate `flag` failed; supplied_values=flag=false))\n",
        )
    );
    assert!(!stdout.contains("ArithmeticException"));
    assert!(!stdout.contains("/ by zero"));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("java.lang"));
}

#[test]
fn jvm_runtime_schema_predicates_are_stack_safe_with_linear_field_work() {
    if jdk_is_unavailable() {
        eprintln!("skipping schema predicate stack verification because a JDK is unavailable");
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness_with_options(
        "runtime-schema-predicate-stack-safety",
        "SchemaPredicateStackSafetyHarness.java",
        r#"
public final class SchemaPredicateStackSafetyHarness {
    private static final class CountingRecord extends java.util.LinkedHashMap<Object, Object> {
        long gets;

        public Object get(Object key) {
            gets += 1L;
            return super.get(key);
        }
    }

    private static long validate(int fieldCount) {
        CountingRecord record = new CountingRecord();
        Object[] names = new Object[fieldCount];
        Object[] predicates = new Object[fieldCount];
        StringBuilder predicate = new StringBuilder();
        for (int index = 0; index < fieldCount; index += 1) {
            String name = "field_" + index;
            names[index] = name;
            predicates[index] = "";
            record.put(name, Long.valueOf(index == 0 ? 1L : 0L));
            if (index > 0) predicate.append(" + ");
            predicate.append(name);
        }
        predicate.append(" > 0");
        Object result = VelnRuntime.validateSchemaRefinementAndPredicates(
            record,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(0) }),
            "LargePredicate",
            VelnRuntime.list("record", VelnRuntime.list()),
            java.util.Arrays.asList(
                "LargePredicate",
                java.util.Arrays.asList(names),
                java.util.Arrays.asList(predicates),
                predicate.toString(),
                java.util.Arrays.asList(predicates)
            )
        );
        if (VelnRuntime.unwrapOk(result) != record) {
            throw new AssertionError("large predicate did not preserve the input record");
        }
        if (record.gets != fieldCount) {
            throw new AssertionError(
                "expected one field lookup per declaration, got " + record.gets
            );
        }
        return record.gets;
    }

    public static void main(String[] args) {
        validate(64);
        long smaller = validate(2048);
        long larger = validate(4096);
        if (larger != smaller * 2L) {
            throw new AssertionError("predicate field work was not linear");
        }
        System.out.println("large predicates remained stack safe with linear field work");
    }
}
"#,
        &program,
        &[],
        &["-Xss256k", "-Xms16m", "-Xmx128m"],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "large predicates remained stack safe with linear field work\n"
    );
    assert!(!String::from_utf8_lossy(&output.stderr).contains("StackOverflowError"));
}

#[test]
fn jvm_runtime_schema_predicates_do_not_traverse_unreferenced_maps() {
    if jdk_is_unavailable() {
        eprintln!(
            "skipping schema predicate map traversal verification because a JDK is unavailable"
        );
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-schema-predicate-unreferenced-map",
        "SchemaPredicateUnreferencedMapHarness.java",
        r#"
public final class SchemaPredicateUnreferencedMapHarness {
    private static final class NonTraversableMap
            extends java.util.LinkedHashMap<Object, Object> {
        public java.util.Set<java.util.Map.Entry<Object, Object>> entrySet() {
            throw new AssertionError("unreferenced dictionary was traversed");
        }
    }

    private static Object metadata(String predicate) {
        return java.util.Arrays.asList(
            "Packet",
            VelnRuntime.list("value", "metadata"),
            VelnRuntime.list("", ""),
            predicate,
            VelnRuntime.list("", "")
        );
    }

    private static Object value(long scalar, Object dictionary) {
        java.util.LinkedHashMap<Object, Object> record =
            new java.util.LinkedHashMap<Object, Object>();
        record.put("value", Long.valueOf(scalar));
        record.put("metadata", dictionary);
        return record;
    }

    private static void requireBoundedFailure(Object result) {
        String rendered = result.toString();
        if (!(rendered.contains("schema.validation_failed")
                    || rendered.contains("schema value validation failed"))
                || rendered.length() > 256
                || rendered.contains("unrelated_key")) {
            throw new AssertionError("unexpected predicate failure: " + rendered);
        }
    }

    public static void main(String[] args) {
        NonTraversableMap dictionary = new NonTraversableMap();
        for (int index = 0; index < 100000; index += 1) {
            dictionary.put("unrelated_key_" + index, Long.valueOf(index));
        }
        Object accepted = value(1L, dictionary);
        Object explicitSuccess = VelnRuntime.validateSchemaRefinementAndPredicates(
            accepted,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(5) }),
            "Packet",
            VelnRuntime.list("record", VelnRuntime.list()),
            metadata("value > 0")
        );
        if (VelnRuntime.unwrapOk(explicitSuccess) != accepted) {
            throw new AssertionError("explicit validation rebuilt the input");
        }
        Object explicitRejected = value(0L, dictionary);
        requireBoundedFailure(VelnRuntime.validateSchemaRefinementAndPredicates(
            explicitRejected,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(5) }),
            "Packet",
            VelnRuntime.list("record", VelnRuntime.list()),
            metadata("value > 0")
        ));
        Object neutralRejected = value(0L, dictionary);
        requireBoundedFailure(VelnRuntime.validateDeclaredSchemaCompositionValue(
            neutralRejected,
            metadata("value > 0")
        ));
        if (((java.util.Map<?, ?>) explicitRejected).get("metadata") != dictionary
                || ((java.util.Map<?, ?>) neutralRejected).get("metadata") != dictionary
                || dictionary.size() != 100000) {
            throw new AssertionError("predicate rejection changed the supplied input");
        }
        System.out.println("unreferenced dictionaries were not traversed");
    }
}
"#,
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "unreferenced dictionaries were not traversed\n"
    );
}

#[test]
fn jvm_runtime_schema_refinement_rejection_leaves_input_unchanged() {
    if jdk_is_unavailable() {
        eprintln!("skipping schema refinement rejection verification because a JDK is unavailable");
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-schema-refinement-rejection-identity",
        "SchemaRefinementRejectionIdentityHarness.java",
        r#"
public final class SchemaRefinementRejectionIdentityHarness {
    public static void main(String[] args) {
        Object statePayload = Long.valueOf(9);
        Object state = VelnRuntime.adt("State::Closed", new Object[] { statePayload });
        Object metadata = VelnRuntime.list("unchanged");
        Object value = VelnRuntime.record("state", state, "metadata", metadata);
        Object suppliedState = VelnRuntime.recordField(value, "state");
        Object suppliedMetadata = VelnRuntime.recordField(value, "metadata");
        Object suppliedStatePayload = VelnRuntime.adtPayload(suppliedState, 0);
        String before = value.toString();
        VelnRuntime.Result result = (VelnRuntime.Result) VelnRuntime.validateSchemaRefinements(
            value,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(7) }),
            "ConnectedPacket",
            VelnRuntime.list("state", "metadata"),
            VelnRuntime.list(VelnRuntime.list("Connected"), VelnRuntime.list()),
            VelnRuntime.list(VelnRuntime.list(), VelnRuntime.list())
        );
        if (result.isOk()
                || !result.toString().contains("schema.variant_refinement_mismatch")) {
            throw new AssertionError("expected validation rejection");
        }
        if (VelnRuntime.recordField(value, "state") != suppliedState
                || VelnRuntime.recordField(value, "metadata") != suppliedMetadata
                || VelnRuntime.adtPayload(suppliedState, 0) != suppliedStatePayload
                || !Long.valueOf(9).equals(suppliedStatePayload)
                || !value.toString().equals(before)) {
            throw new AssertionError("validation changed the rejected input");
        }
        System.out.println("rejection left input unchanged");
    }
}
"#,
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "rejection left input unchanged\n"
    );
}

#[test]
fn jvm_runtime_schema_refinement_plan_traverses_standard_containers_deterministically() {
    if jdk_is_unavailable() {
        eprintln!("skipping container refinement verification because a JDK is unavailable");
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-schema-refinement-containers",
        "SchemaRefinementContainersHarness.java",
        r#"
public final class SchemaRefinementContainersHarness {
    private static Object variant(String expected) {
        return VelnRuntime.list("variant", VelnRuntime.list(expected));
    }

    private static Object field(String name, Object plan) {
        return VelnRuntime.list(name, plan);
    }

    private static VelnRuntime.Result validate(Object value, Object plan) {
        return (VelnRuntime.Result) VelnRuntime.validateSchemaRefinementPlan(
            value,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(37) }),
            "ContainerPacket",
            plan
        );
    }

    private static void requireFailurePath(Object value, Object plan, String path) {
        VelnRuntime.Result result = validate(value, plan);
        if (result.isOk() || !result.toString().contains(path)) {
            throw new AssertionError("expected failure at " + path + ": " + result);
        }
    }

    public static void main(String[] args) {
        Object connected = VelnRuntime.adt("State::Connected", new Object[] {});
        Object closed = VelnRuntime.adt("State::Closed", new Object[] {});
        Object statePlan = variant("Connected");
        Object rootPlan = VelnRuntime.list(
            "record",
            VelnRuntime.list(
                field("optional", VelnRuntime.list("option", statePlan)),
                field(
                    "outcome",
                    VelnRuntime.list("result", statePlan, variant("Closed"))
                ),
                field("linked", VelnRuntime.list("list", statePlan)),
                field("vector", VelnRuntime.list("vec", statePlan)),
                field("table", VelnRuntime.list("dict", statePlan)),
                field(
                    "mixed",
                    VelnRuntime.list(
                        "option",
                        VelnRuntime.list(
                            "vec",
                            VelnRuntime.list(
                                "dict",
                                VelnRuntime.list(
                                    "result",
                                    statePlan,
                                    variant("Closed")
                                )
                            )
                        )
                    )
                )
            )
        );
        Object value = VelnRuntime.record(
            "optional", VelnRuntime.none(),
            "outcome", VelnRuntime.err(closed),
            "linked", VelnRuntime.listCons(connected, VelnRuntime.listCons(connected, VelnRuntime.listNil())),
            "vector", VelnRuntime.list(connected, connected),
            "table", VelnRuntime.dict("two", connected, "one", connected),
            "mixed", VelnRuntime.some(VelnRuntime.list(VelnRuntime.dict("ok", VelnRuntime.ok(connected))))
        );
        VelnRuntime.Result accepted = validate(value, rootPlan);
        if (!accepted.isOk() || accepted.value() != value) {
            throw new AssertionError("successful validation did not preserve input identity");
        }

        Object linked = VelnRuntime.listCons(
            connected,
            VelnRuntime.listCons(closed, VelnRuntime.listCons(closed, VelnRuntime.listNil()))
        );
        Object rejectedList = VelnRuntime.record(
            "optional", VelnRuntime.none(),
            "outcome", VelnRuntime.err(closed),
            "linked", linked,
            "vector", VelnRuntime.list(),
            "table", VelnRuntime.dict(),
            "mixed", VelnRuntime.none()
        );
        requireFailurePath(rejectedList, rootPlan, "/ContainerPacket/linked/1");

        Object vector = VelnRuntime.list(connected, closed, closed);
        Object rejected = VelnRuntime.record(
            "optional", VelnRuntime.none(),
            "outcome", VelnRuntime.err(closed),
            "linked", VelnRuntime.listNil(),
            "vector", vector,
            "table", VelnRuntime.dict(),
            "mixed", VelnRuntime.none()
        );
        Object suppliedVector = VelnRuntime.recordField(rejected, "vector");
        requireFailurePath(rejected, rootPlan, "/ContainerPacket/vector/1");
        if (VelnRuntime.recordField(rejected, "vector") != suppliedVector) {
            throw new AssertionError("failed validation changed input identity");
        }

        Object dictPlan = VelnRuntime.list(
            "record",
            VelnRuntime.list(field("table", VelnRuntime.list("dict", statePlan)))
        );
        String firstUtf8 = "\uE000";
        String laterUtf8 = "\uD800\uDC00";
        Object insertionOne = VelnRuntime.record(
            "table", VelnRuntime.dict(laterUtf8, closed, firstUtf8, closed)
        );
        Object insertionTwo = VelnRuntime.record(
            "table", VelnRuntime.dict(firstUtf8, closed, laterUtf8, closed)
        );
        requireFailurePath(insertionOne, dictPlan, "/ContainerPacket/table/" + firstUtf8);
        requireFailurePath(insertionTwo, dictPlan, "/ContainerPacket/table/" + firstUtf8);

        Object escaped = VelnRuntime.record("table", VelnRuntime.dict("a/b~c", closed));
        requireFailurePath(escaped, dictPlan, "/ContainerPacket/table/a~1b~0c");

        java.util.Map<Object, Object> manyLongKeys =
            new java.util.LinkedHashMap<Object, Object>();
        StringBuilder prefixBuilder = new StringBuilder();
        for (int index = 0; index < 512; index += 1) prefixBuilder.append('a');
        String prefix = prefixBuilder.toString();
        for (int index = 255; index >= 0; index -= 1) {
            String key = prefix + String.format("-%03d", Integer.valueOf(index));
            manyLongKeys.put(key, index == 0 ? closed : connected);
        }
        Object many = VelnRuntime.record("table", manyLongKeys);
        requireFailurePath(many, dictPlan, "/ContainerPacket/table/" + prefix + "-000");
        System.out.println("container refinement traversal passed");
    }
}

"#,
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "container refinement traversal passed\n"
    );
}

#[test]
fn jvm_runtime_schema_refinement_list_fails_at_zero_with_bounded_heap() {
    if jdk_is_unavailable() {
        eprintln!("skipping bounded-list refinement verification because a JDK is unavailable");
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness_with_options(
        "runtime-schema-refinement-bounded-list",
        "SchemaRefinementBoundedListHarness.java",
        r#"
public final class SchemaRefinementBoundedListHarness {
    public static void main(String[] args) {
        Object connected = VelnRuntime.adt("State::Connected", new Object[] {});
        Object closed = VelnRuntime.adt("State::Closed", new Object[] {});
        Object items = VelnRuntime.listNil();
        for (int index = 0; index < 1000000; index += 1) {
            items = VelnRuntime.listCons(connected, items);
        }
        items = VelnRuntime.listCons(closed, items);
        Object plan = VelnRuntime.list(
            "list",
            VelnRuntime.list("variant", VelnRuntime.list("Connected"))
        );
        Object result = VelnRuntime.validateSchemaRefinementPlan(
            items,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(79) }),
            "Packet",
            plan
        );
        String rendered = result.toString();
        if (!rendered.contains("schema.variant_refinement_mismatch")
                || !rendered.contains("ByteOffset(79)")
                || !rendered.contains("/Packet/0")) {
            throw new AssertionError("expected immediate list failure at index zero: " + rendered);
        }
        System.out.println("bounded list refinement failed at index zero");
    }
}
"#,
        &program,
        &[],
        &["-Xms16m", "-Xmx64m"],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "bounded list refinement failed at index zero\n"
    );
}

#[test]
fn jvm_runtime_schema_refinement_vector_is_incremental_with_bounded_heap() {
    if jdk_is_unavailable() {
        eprintln!("skipping bounded-vector refinement verification because a JDK is unavailable");
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness_with_options(
        "runtime-schema-refinement-bounded-vector",
        "SchemaRefinementBoundedVectorHarness.java",
        r#"
public final class SchemaRefinementBoundedVectorHarness {
    private static final Object PLAN = VelnRuntime.list(
        "vec",
        VelnRuntime.list("variant", VelnRuntime.list("Connected"))
    );

    private static VelnRuntime.Result validate(Object value) {
        return (VelnRuntime.Result) VelnRuntime.validateSchemaRefinementPlan(
            value,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(79) }),
            "Packet",
            PLAN
        );
    }

    private static void requireSuccess(Object value) {
        VelnRuntime.Result result = validate(value);
        if (!result.isOk() || result.value() != value) {
            throw new AssertionError("vector success did not preserve input identity");
        }
    }

    private static void requireFailure(Object value, String path) {
        String rendered = validate(value).toString();
        String expected = "Err(WithReason(schema.variant_refinement_mismatch, "
            + "ByteOffset(79), " + path + ", actual variant `Closed`; "
            + "expected one of `Connected`))";
        if (!rendered.equals(expected)) {
            throw new AssertionError("unexpected vector failure: " + rendered);
        }
    }

    public static void main(String[] args) {
        Object connected = VelnRuntime.adt("State::Connected", new Object[] {});
        Object closed = VelnRuntime.adt("State::Closed", new Object[] {});
        requireSuccess(VelnRuntime.list());
        requireSuccess(VelnRuntime.list(connected, connected));
        requireFailure(VelnRuntime.list(connected, closed, connected), "/Packet/1");

        java.util.ArrayList<Object> items = new java.util.ArrayList<Object>(1000001);
        items.add(closed);
        for (int index = 0; index < 1000000; index += 1) items.add(connected);
        requireFailure(items, "/Packet/0");
        System.out.println("bounded vector refinement remained incremental");
    }
}
"#,
        &program,
        &[],
        &["-Xms16m", "-Xmx64m"],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "bounded vector refinement remained incremental\n"
    );
}

#[test]
fn jvm_runtime_schema_refinement_plan_visits_only_actual_source_adt_payloads() {
    if jdk_is_unavailable() {
        eprintln!("skipping source ADT refinement verification because a JDK is unavailable");
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-schema-refinement-source-adt",
        "SchemaRefinementSourceAdtHarness.java",
        r#"
public final class SchemaRefinementSourceAdtHarness {
    private static Object variant(String expected) {
        return VelnRuntime.list("variant", VelnRuntime.list(expected));
    }
    private static Object payload(int index, String segment, Object plan) {
        return VelnRuntime.list(Integer.valueOf(index), segment, plan);
    }
    private static Object sourceAdtPlan() {
        return VelnRuntime.list(
            "adt",
            VelnRuntime.list(),
            VelnRuntime.list(
                VelnRuntime.list("Boxed", VelnRuntime.list(payload(0, "0", variant("Connected")))),
                VelnRuntime.list("Named", VelnRuntime.list(payload(0, "a/b~c", variant("Connected")))),
                VelnRuntime.list("Empty", VelnRuntime.list())
            )
        );
    }
    private static Object rootPlan() {
        return VelnRuntime.list(
            "record",
            VelnRuntime.list(VelnRuntime.list("item", sourceAdtPlan()))
        );
    }
    private static Object orderedPayloadPlan() {
        return VelnRuntime.list(
            Integer.valueOf(2),
            VelnRuntime.list(
                VelnRuntime.list("variant", VelnRuntime.list("Connected")),
                VelnRuntime.list(
                    "adt",
                    VelnRuntime.list(),
                    VelnRuntime.list(VelnRuntime.list(
                        "Pair",
                        VelnRuntime.list(
                            VelnRuntime.list(Integer.valueOf(0), "first", Integer.valueOf(0)),
                            VelnRuntime.list(Integer.valueOf(1), "second", Integer.valueOf(0))
                        )
                    ))
                ),
                VelnRuntime.list(
                    "record",
                    VelnRuntime.list(VelnRuntime.list("item", Integer.valueOf(1)))
                )
            )
        );
    }
    private static Object nestedSourceAdtPlan() {
        return VelnRuntime.list(
            "record",
            VelnRuntime.list(VelnRuntime.list(
                "item",
                VelnRuntime.list(
                    "adt",
                    VelnRuntime.list(),
                    VelnRuntime.list(VelnRuntime.list(
                        "Nested",
                        VelnRuntime.list(payload(0, "child", sourceAdtPlan()))
                    ))
                )
            ))
        );
    }
    private static Object validateWithPlan(Object value, Object plan) {
        return VelnRuntime.validateSchemaRefinementPlan(
            VelnRuntime.record("item", value),
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(43) }),
            "Packet",
            plan
        );
    }
    private static Object validate(Object value) {
        return validateWithPlan(value, rootPlan());
    }
    public static void main(String[] args) {
        Object connected = VelnRuntime.adt("State::Connected", new Object[] {});
        Object closed = VelnRuntime.adt("State::Closed", new Object[] {});
        Object accepted = VelnRuntime.record(
            "item",
            VelnRuntime.adt("Box::Boxed", new Object[] { connected })
        );
        Object acceptedResult = VelnRuntime.validateSchemaRefinementPlan(
            accepted,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(43) }),
            "Packet",
            rootPlan()
        );
        if (VelnRuntime.unwrapOk(acceptedResult) != accepted) {
            throw new AssertionError("source ADT validation rebuilt the input");
        }
        validate(VelnRuntime.adt("Box::Empty", new Object[] {}));
        System.out.println(validate(VelnRuntime.adt("Box::Boxed", new Object[] { closed })));
        System.out.println(validate(VelnRuntime.adt("Box::Named", new Object[] { closed })));
        System.out.println(validateWithPlan(
            VelnRuntime.adt("Pair::Pair", new Object[] { connected, closed }),
            orderedPayloadPlan()
        ));
        System.out.println(validateWithPlan(
            VelnRuntime.adt(
                "Outer::Nested",
                new Object[] { VelnRuntime.adt("Box::Boxed", new Object[] { closed }) }
            ),
            nestedSourceAdtPlan()
        ));
        System.out.println("source ADT success preserved input identity");
    }
}
"#,
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "Err(WithReason(schema.variant_refinement_mismatch, ",
            "ByteOffset(43), /Packet/item/Boxed/0, actual variant `Closed`; ",
            "expected one of `Connected`))\n",
            "Err(WithReason(schema.variant_refinement_mismatch, ",
            "ByteOffset(43), /Packet/item/Named/a~1b~0c, actual variant `Closed`; ",
            "expected one of `Connected`))\n",
            "Err(WithReason(schema.variant_refinement_mismatch, ",
            "ByteOffset(43), /Packet/item/Pair/second, actual variant `Closed`; ",
            "expected one of `Connected`))\n",
            "Err(WithReason(schema.variant_refinement_mismatch, ",
            "ByteOffset(43), /Packet/item/Nested/child/Boxed/0, actual variant `Closed`; ",
            "expected one of `Connected`))\n",
            "source ADT success preserved input identity\n"
        )
    );
}

#[test]
fn jvm_runtime_schema_refinement_plan_traverses_deep_recursive_values_iteratively() {
    if jdk_is_unavailable() {
        eprintln!("skipping deep recursive refinement verification because a JDK is unavailable");
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-schema-refinement-deep-recursive-source-adt",
        "SchemaRefinementDeepRecursiveSourceAdtHarness.java",
        r#"
public final class SchemaRefinementDeepRecursiveSourceAdtHarness {
    private static final Object PLAN = plan();

    private static Object plan() {
        Object state = VelnRuntime.list("variant", VelnRuntime.list("Connected"));
        Object optionalRecursive = VelnRuntime.list("option", Integer.valueOf(2));
        Object recursive = VelnRuntime.list(
            "adt",
            VelnRuntime.list("Next"),
            VelnRuntime.list(
                VelnRuntime.list(
                    "Next",
                    VelnRuntime.list(
                        VelnRuntime.list(Integer.valueOf(0), "state/value~", Integer.valueOf(0)),
                        VelnRuntime.list(Integer.valueOf(1), "next/value~", Integer.valueOf(1))
                    )
                )
            )
        );
        Object root = VelnRuntime.list(
            "record",
            VelnRuntime.list(VelnRuntime.list("item", Integer.valueOf(2)))
        );
        return VelnRuntime.list(
            Integer.valueOf(3),
            VelnRuntime.list(
                state,
                optionalRecursive,
                recursive,
                root
            )
        );
    }

    private static Object value(int depth, String state) {
        Object item = VelnRuntime.adt("Node::Next", new Object[] {
            VelnRuntime.adt("State::" + state, new Object[] {}),
            VelnRuntime.none()
        });
        for (int index = 0; index < depth; index += 1) {
            item = VelnRuntime.adt("Node::Next", new Object[] {
                VelnRuntime.adt("State::Connected", new Object[] {}),
                VelnRuntime.some(item)
            });
        }
        return VelnRuntime.record("item", item);
    }

    private static Object constructorFailure(int depth) {
        Object item = VelnRuntime.adt("Node::End", new Object[] {});
        for (int index = 0; index < depth; index += 1) {
            item = VelnRuntime.adt("Node::Next", new Object[] {
                VelnRuntime.adt("State::Connected", new Object[] {}),
                VelnRuntime.some(item)
            });
        }
        return VelnRuntime.record("item", item);
    }

    private static VelnRuntime.Result validate(Object value) {
        return (VelnRuntime.Result) VelnRuntime.validateSchemaRefinementPlan(
            value,
            VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(71) }),
            "Packet",
            PLAN
        );
    }

    private static long allocatedByValidation(
        com.sun.management.ThreadMXBean allocations,
        Object value
    ) {
        long thread = Thread.currentThread().getId();
        long before = allocations.getThreadAllocatedBytes(thread);
        VelnRuntime.Result result = validate(value);
        long allocated = allocations.getThreadAllocatedBytes(thread) - before;
        if (!result.isOk() || result.value() != value) {
            throw new AssertionError("deep recursive validation did not preserve input identity");
        }
        return allocated;
    }

    public static void main(String[] args) {
        validate(value(256, "Connected"));
        com.sun.management.ThreadMXBean allocations =
            (com.sun.management.ThreadMXBean) java.lang.management.ManagementFactory
                .getThreadMXBean();
        if (!allocations.isThreadAllocatedMemorySupported()) {
            throw new AssertionError("thread allocation accounting is required");
        }
        allocations.setThreadAllocatedMemoryEnabled(true);
        Object small = value(2000, "Connected");
        Object large = value(4000, "Connected");
        long smallBytes = allocatedByValidation(allocations, small);
        long largeBytes = allocatedByValidation(allocations, large);
        if (largeBytes > smallBytes * 3L) {
            throw new AssertionError(
                "deep validation allocation did not scale linearly: "
                    + smallBytes + " -> " + largeBytes
            );
        }

        int failureDepth = 64;
        StringBuilder path = new StringBuilder("/Packet/item");
        for (int index = 0; index < failureDepth; index += 1) {
            path.append("/Next/next~1value~0");
        }
        path.append("/Next/state~1value~0");
        String expected = "Err(WithReason(schema.variant_refinement_mismatch, "
            + "ByteOffset(71), " + path + ", actual variant `Closed`; "
            + "expected one of `Connected`))";
        String actual = validate(value(failureDepth, "Closed")).toString();
        if (!actual.equals(expected)) {
            throw new AssertionError("unexpected deep failure path: " + actual);
        }
        String expectedConstructorPath = "/Packet/item";
        for (int index = 0; index < failureDepth; index += 1) {
            expectedConstructorPath += "/Next/next~1value~0";
        }
        String expectedConstructorFailure =
            "Err(WithReason(schema.variant_refinement_mismatch, "
            + "ByteOffset(71), " + expectedConstructorPath + ", actual variant `End`; "
            + "expected one of `Next`))";
        String actualConstructorFailure = validate(constructorFailure(failureDepth)).toString();
        if (!actualConstructorFailure.equals(expectedConstructorFailure)) {
            throw new AssertionError(
                "unexpected deep constructor failure path: " + actualConstructorFailure
            );
        }
        System.out.println("deep recursive refinement traversal passed");
    }
}
"#,
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "deep recursive refinement traversal passed\n"
    );
}

#[test]
fn jvm_runtime_preserves_cancellation_entering_host_connect_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-connect-cancellation",
        "ConnectCancellationHarness.java",
        include_str!("../../test-support/ConnectCancellationHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "connect cancellation remained primary\n"
    );
}

#[test]
fn jvm_runtime_does_not_classify_runtime_failure_text_as_cancellation_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-cancellation-identity",
        "CancellationIdentityHarness.java",
        include_str!("../../test-support/CancellationIdentityHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "runtime failure identity remained primary\n"
    );
}

#[test]
fn jvm_runtime_cancellable_wait_preserves_host_interruption_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-cancellable-wait-interruption",
        "CancellableWaitInterruptionHarness.java",
        include_str!("../../test-support/CancellableWaitInterruptionHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "cancellable wait preserved host interruption state\n"
    );
}

#[test]
fn jvm_runtime_preserves_network_system_commit_and_ownership_invariants_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_network_facade_entry_to_ir("", "write_all_selected");
    let program = generate_classfiles_with_entry(&ir, "write_all_selected");
    let output = run_java_runtime_harness_with_env(
        "runtime-network-system-lifecycle",
        "NetworkSystemLifecycleHarness.java",
        include_str!("../../test-support/NetworkSystemLifecycleHarness.java"),
        &program,
        &[
            ("VELN_RESULT_ERRORS", "result-errors.tsv"),
            ("VELN_TRANSPORT_ERRORS", "transport-errors.tsv"),
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "network system lifecycle invariants held\n"
    );
}

#[test]
fn jvm_runtime_concurrent_cancellation_preserves_cleanup_before_join_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir(include_str!("../../test-support/join_blocking.veln"));
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-join-cleanup-blocking",
        "JoinBlockingHarness.java",
        include_str!("../../test-support/JoinBlockingHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "concurrent cancellation preserved cleanup completion ordering\n"
    );
}

#[test]
fn jvm_runtime_cleanup_diagnostics_aggregate_nested_failures_linearly_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-cleanup-diagnostic-growth",
        "CleanupDiagnosticGrowthHarness.java",
        include_str!("../../test-support/CleanupDiagnosticGrowthHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "cleanup diagnostics aggregate nested failures linearly\n"
    );
}

#[test]
fn jvm_runtime_bounds_standard_input_read_ahead_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-stdin-backpressure",
        "RuntimeStdinBackpressureHarness.java",
        RUNTIME_STDIN_BACKPRESSURE_HARNESS,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reads = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<usize>()
        .expect("harness should print its input read count");
    assert!(reads <= 3, "stdin pump read ahead {reads} chunks");
}

#[test]
fn jvm_runtime_rechecks_partial_socket_write_deadline_and_cancellation_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-socket-partial-write",
        "RuntimeSocketPartialWriteHarness.java",
        RUNTIME_SOCKET_PARTIAL_WRITE_HARNESS,
        &program,
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("Operation not permitted") {
        return;
    }
    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "DeadlineExpired\nCancelled\n"
    );
}

#[test]
fn jvm_runtime_preserves_path_values_across_standard_calls_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-path-values",
        "RuntimePathHarness.java",
        RUNTIME_PATH_HARNESS,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "Ok(true)\nOk(true)\n"
    );
}

#[test]
fn jvm_runtime_reports_receiver_list_timeout_result_outcomes_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-channel-select-many-timeout-result",
        "RuntimeChannelSelectManyTimeoutResultHarness.java",
        RUNTIME_CHANNEL_SELECT_MANY_TIMEOUT_RESULT_HARNESS,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "Ok(Some({index=1, value=21}))\n",
            "Ok(None)\n",
            "Err(interrupted)\n",
            "Err(cancelled)\n",
            "Err(cancelled)\n",
        )
    );
}

#[test]
fn jvm_runtime_list_helpers_traverse_large_lists_iteratively_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-list-helpers",
        "RuntimeListHarness.java",
        RUNTIME_LIST_HARNESS,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "20000:20000:true:false:2:Err(stop)\n"
    );
}

#[test]
fn jvm_runtime_reads_and_writes_byte_views_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir(concat!(
        "schema WidthFixture\n",
        "  format binary\n",
        "  short_value: UInt16be\n",
        "  wide_value: UInt32be\n",
        "end\n",
        "schema ValidationFixture\n",
        "  format binary\n",
        "  length: UInt24be\n",
        "  padding_length: UInt8 where padding_length <= length\n",
        "end\n",
        "pub fn decode_width_fixture(view: ByteView) -> Result<{short_value: Int, wide_value: Int}, String>\n",
        "  byte_decode_width_fixture(view)\n",
        "end\n",
        "pub fn decode_validation_fixture(view: ByteView) -> Result<{length: Int, padding_length: Int}, String>\n",
        "  byte_decode_validation_fixture(view)\n",
        "end\n",
        "pub fn main() -> ()\n",
        "  ()\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-byte-view",
        "RuntimeByteViewHarness.java",
        RUNTIME_BYTE_VIEW_HARNESS,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "Ok(1)\n",
            "Ok(258)\n",
            "Ok(66051)\n",
            "Ok(513)\n",
            "Ok(197121)\n",
            "ByteCount(3)\n",
            "Ok(258)\n",
            "Ok(3)\n",
            "Ok(515)\n",
            "Cons(ByteChunk([Byte(1), Byte(2)]), Cons(ByteChunk([Byte(3)]), Nil))\n",
            "Err(byte view count exceeds view length)\n",
            "Ok(16909311)\n",
            "Ok(2147483647)\n",
            "Ok(4294967295)\n",
            "Ok(1099511627775)\n",
            "Ok(281474976710655)\n",
            "Ok(2147483647)\n",
            "Ok(4294967295)\n",
            "Ok(1099511627775)\n",
            "Ok(281474976710655)\n",
            "Ok(9223372036854775807)\n",
            "Ok(9223372036854775807)\n",
            "Ok(ByteChunk([Byte(52), Byte(18)]))\n",
            "Ok(ByteChunk([Byte(3), Byte(2), Byte(1)]))\n",
            "Ok(ByteChunk([Byte(4), Byte(3), Byte(2), Byte(1)]))\n",
            "Err(byte read requires 3 bytes but view has 2)\n",
            "Err(byte read requires 3 bytes but view has 2)\n",
            "Err(byte view range exceeds chunk length)\n",
            "Err(byte_write_u8_be value must be between 0 and 255)\n",
            "Err(byte_write_u32_le value must be between 0 and 4294967295)\n",
            "Err(byte_read_u31_be value exceeds maximum 2147483647)\n",
            "Err(byte_read_u31_le value exceeds maximum 2147483647)\n",
            "Err(byte_read_u64_be value exceeds maximum 9223372036854775807)\n",
            "Err(byte_read_u64_le value exceeds maximum 9223372036854775807)\n",
            "Ok({length=5, kind=1, flags=4, stream_id=1})\n",
            "Ok({short_value=4660, wide_value=3735928559})\n",
            "Ok({length=5, padding_length=4})\n",
            "Err(schema validation failed at byte offset 3)\n",
            "Err(reserved bits mismatch at byte offset 5)\n",
        )
    );
}

#[test]
fn jvm_runtime_byte_chunk_slicing_has_linear_work_and_bounded_retention_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-byte-chunk-slice-work",
        "ByteChunkSliceWorkHarness.java",
        include_str!("../../test-support/ByteChunkSliceWorkHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "byte chunk slicing remained linear and retention stayed bounded\n"
    );
}

#[test]
fn io_copy_partial_writes_materialize_suffixes_with_linear_work_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_with_standard_modules_to_ir(include_str!(
        "../../test-support/io_copy_suffix_work.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "io-copy-suffix-work",
        "IoCopySuffixWorkHarness.java",
        include_str!("../../test-support/IoCopySuffixWorkHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "copy suffix materialization remained within its linear bound\n"
    );
}

#[test]
fn bytecode_backend_public_list_helpers_traverse_large_lists_iteratively_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir(concat!(
        "fn add(total: Int, value: Int) -> Int\n",
        "  total + value\n",
        "end\n",
        "fn double(value: Int) -> Int\n",
        "  value * 2\n",
        "end\n",
        "fn keep_one(value: Int) -> Bool\n",
        "  value == 1\n",
        "end\n",
        "fn ok_next(value: Int) -> Result<Int, String>\n",
        "  Ok(value + 1)\n",
        "end\n",
        "fn stop_at_two(value: Int) -> Result<Int, String>\n",
        "  match value == 2\n",
        "    true => Err(\"stop\")\n",
        "    false => Ok(value)\n",
        "  end\n",
        "end\n",
        "pub fn consume(values: List<Int>) -> () effects [stdio]\n",
        "  let mapped: List<Int> = list_map(values, double)\n",
        "  let tried: Result<List<Int>, String> = list_try_map(values, ok_next)\n",
        "  stdio::println(int_to_string(list_fold(values, 0, add)))\n",
        "  stdio::println(int_to_string(list_fold(mapped, 0, add)))\n",
        "  stdio::println(int_to_string(list_fold(list_filter(values, keep_one), 0, add)))\n",
        "  match tried\n",
        "    Ok(items) => stdio::println(int_to_string(list_fold(items, 0, add)))\n",
        "    Err(error) => stdio::println(error)\n",
        "  end\n",
        "  stdio::println(match list_try_map(list_cons(1, list_cons(2, values)), stop_at_two)\n",
        "    Ok(_) => \"unexpected\"\n",
        "    Err(error) => error\n",
        "  end)\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "consume");
    let output = run_java_runtime_harness(
        "public-list-helpers",
        "PublicListHelperHarness.java",
        PUBLIC_LIST_HELPER_HARNESS,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "20000\n40000\n20000\n40000\nstop\n"
    );
}

#[test]
fn jvm_runtime_cancellation_capability_publication_and_validation_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-cancellation-capability",
        "CancellationCapabilityHarness.java",
        include_str!("../../test-support/CancellationCapabilityHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "cancellation publication and host validation preserved\n"
    );
}
