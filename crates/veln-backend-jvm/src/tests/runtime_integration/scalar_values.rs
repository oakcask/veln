use super::*;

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
            "    require(!value(VelnRuntime.equal(java.util.List.of(nan), java.util.List.of(nan))), \"NaN element equality\");\n",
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
