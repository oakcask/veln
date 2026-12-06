pub(in super::super) const RUNTIME_LIST_HARNESS: &str = r#"
public final class RuntimeListHarness {
    private static int foldCalls = 0;
    private static int tryCalls = 0;

    public static void main(String[] args) {
        Object values = VelnRuntime.listNil();
        for (int index = 0; index < 20000; index += 1) {
            values = VelnRuntime.listCons(Long.valueOf(1), values);
        }
        Object reversed = VelnRuntime.listReverse(values);
        Object total = VelnRuntime.listFold(reversed, Long.valueOf(0), new VelnRuntime.Fn() {
            public Object call(Object... args) {
                foldCalls += 1;
                return Long.valueOf(((Long) args[0]).longValue() + ((Long) args[1]).longValue());
            }
        });
        Object kept = VelnRuntime.listFilter(reversed, new VelnRuntime.Fn() {
            public Object call(Object... args) {
                return Boolean.TRUE;
            }
        });
        Object tried = VelnRuntime.listTryMap(
            VelnRuntime.listCons(
                Long.valueOf(1),
                VelnRuntime.listCons(Long.valueOf(2), VelnRuntime.listCons(Long.valueOf(3), VelnRuntime.listNil()))
            ),
            new VelnRuntime.Fn() {
                public Object call(Object... args) {
                    tryCalls += 1;
                    if (((Long) args[0]).longValue() == 2L) {
                        return VelnRuntime.err("stop");
                    }
                    return VelnRuntime.ok(args[0]);
                }
            }
        );
        System.out.println(
            total
                + ":"
                + foldCalls
                + ":"
                + VelnRuntime.listIsEmpty(VelnRuntime.listNil())
                + ":"
                + VelnRuntime.listIsEmpty(kept)
                + ":"
                + tryCalls
                + ":"
                + tried
        );
    }
}
"#;

pub(in super::super) const PUBLIC_LIST_HELPER_HARNESS: &str = r#"
public final class PublicListHelperHarness {
    public static void main(String[] args) {
        Object values = VelnRuntime.listNil();
        for (int index = 0; index < 20000; index += 1) {
            values = VelnRuntime.listCons(Long.valueOf(1), values);
        }
        VelnProgram.fn_consume(values);
    }
}
"#;
