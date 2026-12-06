use super::*;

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
