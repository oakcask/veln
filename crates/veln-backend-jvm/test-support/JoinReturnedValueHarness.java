import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

public final class JoinReturnedValueHarness {
    private static final long TIMEOUT_SECONDS = 5;

    public static void main(String[] args) throws Exception {
        checkCloseDispatch();
        checkJoins("ordinary value", spawn(() -> 7L), true, 7L);
        checkJoins("nested application Err", spawn(() -> VelnRuntime.err("application error")),
            true, VelnRuntime.err("application error"));
        checkJoins("value returned after cancellation", returnAfterCancellation(), false, "cancelled");
        checkJoins("worker unwound by cancellation", unwindOnCancellation(), false, "cancelled");
        checkPublicFailurePropagation();
        checkInterruptedWaits();
        System.out.println("join boundaries preserved outcomes and public join propagated worker failures");
    }

    private static Object returnAfterCancellation() throws Exception {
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
            require(started.await(TIMEOUT_SECONDS, TimeUnit.SECONDS), "value worker did not start");
            VelnRuntime.taskCancel(task);
        }
        Object returned = future(task).get(TIMEOUT_SECONDS, TimeUnit.SECONDS);
        require(Long.valueOf(7).equals(returned), "worker did not return 7 after cancellation: " + returned);
        return task;
    }

    private static Object unwindOnCancellation() throws Exception {
        var started = new CountDownLatch(1);
        var unwound = new CountDownLatch(1);
        var channel = VelnRuntime.channelBounded(0L);
        var receiver = VelnRuntime.recordField(channel, "rx");
        Object task = spawn(() -> {
            started.countDown();
            try {
                return VelnRuntime.channelRecv(receiver);
            } finally {
                unwound.countDown();
            }
        });
        try {
            require(started.await(TIMEOUT_SECONDS, TimeUnit.SECONDS), "cancellable worker did not start");
            VelnRuntime.taskCancel(task);
            Object returned = future(task).get(TIMEOUT_SECONDS, TimeUnit.SECONDS);
            throw new AssertionError("cancellable worker returned normally: " + returned);
        } catch (ExecutionException failure) {
            require(failure.getCause().getClass().getName().equals("VelnRuntime$TaskCancellationFailure"),
                "worker must unwind via task cancellation: " + failure.getCause());
            require(unwound.getCount() == 0, "worker did not unwind before publishing its outcome");
        } finally {
            // Release the backing JVM thread if the cancellation assertion fails.
            VelnRuntime.channelClose(VelnRuntime.recordField(channel, "tx"));
        }
        return task;
    }

    private static void checkInterruptedWaits() throws Exception {
        var release = new CountDownLatch(1);
        Object task = spawn(() -> {
            try {
                require(release.await(3 * TIMEOUT_SECONDS, TimeUnit.SECONDS), "worker was not released");
                return 7L;
            } catch (InterruptedException interrupted) {
                throw new AssertionError("a host wait interrupt reached the worker", interrupted);
            }
        });
        try {
            for (Join join : Join.values()) {
                var failure = new AtomicReference<Throwable>();
                // This is a plain JVM waiter, not a Veln task. It gets an
                // interrupt but no task cancellation request is made.
                var waiter = new Thread(() -> {
                    try {
                        checkJoin(join, "host-interrupted wait", task, false, "interrupted", true);
                    } catch (Throwable error) {
                        failure.set(error);
                    }
                }, join.method + "-interruption-probe");
                waiter.setDaemon(true);
                waiter.start();
                awaitParkedJoin(waiter, join);
                waiter.interrupt();
                waiter.join(TimeUnit.SECONDS.toMillis(TIMEOUT_SECONDS));
                require(!waiter.isAlive(), join + " did not return after host interruption");
                if (failure.get() != null) throw new AssertionError(join + " interrupted wait failed", failure.get());
                require(!future(task).isDone(), join + " interrupted the worker instead of just its own wait");
            }
        } finally {
            release.countDown();
        }
        checkJoins("worker released after host-interrupted waits", task, true, 7L);
    }

    private static void checkPublicFailurePropagation() throws Exception {
        var contract = expectPublicFailure("contract failure",
            spawn(() -> VelnProgram.fn_fail_contract()));
        require(contract.getClass().getName().equals("VelnRuntime$ContractFailure"),
            "public join changed the contract failure category: " + contract);
        require(contract.getMessage().contains("contract failure: require `false`"),
            "public join lost contract failure context: " + contract);
        var contractFailure = (VelnRuntime.ContractFailure) contract;
        require(contractFailure.sourceFile.equals("main.veln")
                && contractFailure.startLine == 53 && contractFailure.startColumn == 2,
            "public join lost the contract source location: " + contractFailure.sourceFile + ":"
                + contractFailure.startLine + ":" + contractFailure.startColumn);

        var runtimeTask = spawn(() -> VelnRuntime.shiftLeft(1L, 67L));
        var runtime = expectPublicFailure("runtime failure", runtimeTask);
        require(runtime.getClass().getName().equals("VelnRuntime$RuntimeFailure"),
            "public join changed the runtime failure category: " + runtime);
        require(runtime.getMessage().startsWith("invalid shift count 67"),
            "public join changed the runtime failure message: " + runtime);

        var host = new IllegalStateException("task cancelled");
        VelnRuntime.attachCleanupFailure(host, new IllegalArgumentException("cleanup marker"));
        var observedHost = expectPublicFailure("host failure with cancellation-like text", spawn(() -> {
            throw host;
        }));
        require(observedHost == host, "public join did not preserve host failure identity");
        require(observedHost.getSuppressed().length == 1
                && "cleanup marker".equals(observedHost.getSuppressed()[0].getMessage()),
            "public join lost host failure cleanup context");

        Object child = spawn(() -> { throw host; });
        Object parent = spawn(() -> VelnRuntime.taskJoin(child));
        require(expectPublicFailure("nested join", parent) == host,
            "nested public join did not preserve the original failure");

        var release = new Object();
        var started = new CountDownLatch(1);
        Object cancelledFailure;
        synchronized (release) {
            cancelledFailure = spawn(() -> {
                started.countDown();
                synchronized (release) { throw host; }
            });
            require(started.await(TIMEOUT_SECONDS, TimeUnit.SECONDS),
                "failure-after-cancellation worker did not start");
            VelnRuntime.taskCancel(cancelledFailure);
        }
        require(expectPublicFailure("failure after cancellation request", cancelledFailure) == host,
            "a cancellation request relabeled an observed worker failure");
    }

    private static Throwable expectPublicFailure(String scenario, Object task) {
        try {
            VelnRuntime.taskJoin(task);
            throw new AssertionError(scenario + ": worker failure returned instead of propagating");
        } catch (AssertionError assertion) {
            throw assertion;
        } catch (Throwable failure) {
            return failure;
        }
    }

    private static void awaitParkedJoin(Thread waiter, Join join) {
        long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(TIMEOUT_SECONDS);
        while (waiter.isAlive() && System.nanoTime() < deadline) {
            if (waiter.getState() == Thread.State.WAITING) {
                boolean inJoin = false;
                boolean inGet = false;
                for (var frame : waiter.getStackTrace()) {
                    inJoin |= frame.getClassName().equals("VelnRuntime") && frame.getMethodName().equals(join.method);
                    inGet |= frame.getClassName().equals("java.util.concurrent.FutureTask")
                        && frame.getMethodName().equals("get");
                }
                if (inJoin && inGet) return;
            }
            Thread.yield();
        }
        throw new AssertionError(join + " never parked on the incomplete worker's future");
    }

    private static Future<?> future(Object task) throws Exception {
        var field = task.getClass().getDeclaredField("future");
        field.setAccessible(true);
        return (Future<?>) field.get(task);
    }

    private static Object spawn(java.util.function.Supplier<Object> job) {
        return VelnRuntime.taskSpawn((VelnRuntime.Fn) ignored -> job.get());
    }

    private enum Join {
        PUBLIC("taskJoin"), HTTP2("http2JoinWithNetworkCleanup");

        private final String method;

        Join(String method) { this.method = method; }

        Object invoke(Object task, Object stream, Object listener) {
            return this == PUBLIC ? VelnRuntime.taskJoin(task)
                : VelnRuntime.http2JoinWithNetworkCleanup(task, stream, VelnRuntime.some(listener));
        }
    }

    private static void checkJoins(String scenario, Object task, boolean ok, Object expected) {
        for (Join join : Join.values()) checkJoin(join, scenario, task, ok, expected, false);
    }

    private static void checkJoin(Join join, String scenario, Object task, boolean ok, Object expected,
                                  boolean interrupted) {
        String label = join + " / " + scenario;
        checkProbe(label, VelnRuntime.listNil(), resources -> {
            Object value = join.invoke(task, resources[0], resources[1]);
            // Read and clear the flag before the Veln probe reads its trace.
            require(Thread.interrupted() == interrupted, label + ": unexpected host interruption state");
            checkResult(label, value, ok, expected);
            return VelnRuntime.UNIT;
        });
    }

    private static void checkCloseDispatch() {
        // A propagated failure must reach both close arms through the same
        // owned-resource probe used for the no-close outcomes.
        Object task = spawn(() -> VelnRuntime.shiftLeft(1L, 67L));
        Object expected = VelnRuntime.listCons("close_stream",
            VelnRuntime.listCons("close_listener", VelnRuntime.listNil()));
        checkProbe("HTTP2 / propagated worker failure", expected, resources -> {
            try {
                Join.HTTP2.invoke(task, resources[0], resources[1]);
                throw new AssertionError("worker failure returned instead of propagating");
            } catch (VelnRuntime.RuntimeFailure failure) {
                require(failure.getMessage().startsWith("invalid shift count 67"),
                    "expected worker's shift failure, got " + failure);
            }
            return VelnRuntime.UNIT;
        });
    }

    private static void checkProbe(String label, Object expected, VelnRuntime.Fn run) {
        var probe = (VelnRuntime.Result) VelnProgram.fn_probe_join(run);
        require(probe.isOk(), label + ": network probe failed: " + probe);
        require(Boolean.TRUE.equals(VelnRuntime.equal(expected, probe.value())),
            label + ": expected closes " + expected + ", got " + probe.value());
    }

    private static void checkResult(String label, Object value, boolean ok, Object expected) {
        var result = (VelnRuntime.Result) value;
        require(result.isOk() == ok, label + ": unexpected result kind: " + result);
        if (!ok) {
            require(result.value().getClass().getName().equals("VelnRuntime$JoinErrorValue"),
                label + ": expected a typed JoinError, got " + result);
            require(expected.equals(result.value().toString()),
                label + ": expected Err(" + expected + "), got " + result);
            require(Boolean.valueOf("cancelled".equals(expected)).equals(VelnRuntime.taskJoinErrorIsCancelled(result.value())),
                label + ": unexpected cancellation classification: " + result);
        } else if (expected instanceof VelnRuntime.Result applicationError) {
            require(result.value() instanceof VelnRuntime.Result inner && !inner.isOk()
                    && applicationError.value().equals(inner.value()),
                label + ": expected nested application Err, got " + result);
        } else {
            require(expected.equals(result.value()), label + ": expected Ok(" + expected + "), got " + result);
        }
    }

    private static void require(boolean condition, String message) {
        if (!condition) throw new AssertionError(message);
    }
}
