use super::*;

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
