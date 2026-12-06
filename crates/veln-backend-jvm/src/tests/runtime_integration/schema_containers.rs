use super::*;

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
