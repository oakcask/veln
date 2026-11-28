public final class ChildHandlerInheritanceHarness {
    private static final String EFFECT = "fixture_effects::Selected";

    private static void require(boolean condition, String message) {
        if (!condition) throw new AssertionError(message);
    }

    private static void push(String value) {
        VelnRuntime.pushHandler(
            EFFECT,
            new Object[] { "value" },
            new Object[] { (VelnRuntime.Fn) (Object... ignored) -> value },
            new Object[0]
        );
    }

    private static String selected() {
        return (String) VelnRuntime.perform(EFFECT, "value", new Object[0]);
    }

    public static void main(String[] args) {
        java.util.concurrent.atomic.AtomicReference<String> inheritedInner =
            new java.util.concurrent.atomic.AtomicReference<String>();
        java.util.concurrent.atomic.AtomicReference<String> inheritedOuter =
            new java.util.concurrent.atomic.AtomicReference<String>();
        java.util.concurrent.atomic.AtomicReference<Throwable> childFailure =
            new java.util.concurrent.atomic.AtomicReference<Throwable>();

        push("outer");
        push("inner");
        Object child = VelnRuntime.taskSpawn((VelnRuntime.Fn) (Object... ignored) -> {
            try {
                inheritedInner.set(selected());
                // Test-only probe: expose the next copied frame in this child.
                VelnRuntime.popHandler();
                inheritedOuter.set(selected());
            } catch (Throwable failure) {
                childFailure.set(failure);
            }
            return VelnRuntime.UNIT;
        });
        VelnRuntime.taskJoin(child);

        require(childFailure.get() == null, "child handler probe failed: " + childFailure.get());
        require("inner".equals(inheritedInner.get()), "child did not inherit the inner frame first");
        require("outer".equals(inheritedOuter.get()), "child did not retain the shadowed outer frame");
        require("inner".equals(selected()), "child-local probing changed the parent handler stack");

        VelnRuntime.popHandler();
        VelnRuntime.popHandler();
    }
}
