import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;

public final class JoinReturnedValueHarness {
    public static void main(String[] args) throws Exception {
        checkJoins(spawn(() -> 7L), false, 7L);
        checkJoins(spawn(() -> VelnRuntime.err("application error")), false, "application error");

        var started = new CountDownLatch(1);
        var beforeReturn = new Object();
        Object task;
        synchronized (beforeReturn) {
            task = spawn(() -> {
                started.countDown();
                // Monitor entry is not interruptible. This host job returns
                // normally without passing a Veln cancellation checkpoint.
                synchronized (beforeReturn) {
                    return 7L;
                }
            });
            require(started.await(5, TimeUnit.SECONDS), "worker did not start");
            VelnRuntime.taskCancel(task);
        }
        var field = task.getClass().getDeclaredField("future");
        field.setAccessible(true);
        var future = (Future<?>) field.get(task);
        require(Long.valueOf(7).equals(future.get(5, TimeUnit.SECONDS)),
            "worker did not complete normally after the cancellation request");
        checkJoins(task, true, 7L);
        System.out.println("join classified a returned value after cancellation");
    }

    private static Object spawn(java.util.function.Supplier<Object> job) {
        return VelnRuntime.taskSpawn(new VelnRuntime.Fn() {
            public Object call(Object... ignored) { return job.get(); }
        });
    }

    private static void checkJoins(Object task, boolean cancelled, Object expected) {
        checkResult("public join", VelnRuntime.taskJoin(task), cancelled, expected);
        // No owned resource is used when the worker returned a value.
        checkResult("HTTP/2 join adapter", VelnRuntime.http2JoinWithNetworkCleanup(task, null, null),
            cancelled, expected);
    }

    private static void checkResult(String join, Object value, boolean cancelled, Object expected) {
        var result = (VelnRuntime.Result) value;
        if (cancelled) {
            require(!result.isOk() && Boolean.TRUE.equals(VelnRuntime.taskJoinErrorIsCancelled(result.value())),
                join + " must report worker cancellation, got " + result);
        } else if (expected instanceof Long) {
            require(result.isOk() && expected.equals(result.value()), join + " must return Ok(7), got " + result);
        } else {
            require(result.isOk() && result.value() instanceof VelnRuntime.Result inner
                && !inner.isOk() && expected.equals(inner.value()),
                join + " must preserve the nested application Err, got " + result);
        }
    }

    private static void require(boolean condition, String message) {
        if (!condition) throw new AssertionError(message);
    }
}
