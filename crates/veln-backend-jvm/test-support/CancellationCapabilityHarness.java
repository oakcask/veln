// Host contract: owner requests publish monotonically to observers on other
// JVM threads, and malformed host values cannot cross the capability boundary.
public final class CancellationCapabilityHarness {
    private static void require(boolean condition, String message) {
        if (!condition) throw new AssertionError(message);
    }

    private static void rejects(Runnable operation, String expected) {
        try {
            operation.run();
            throw new AssertionError("malformed host value was accepted");
        } catch (RuntimeException failure) {
            require(expected.equals(failure.getMessage()), "unexpected validation failure: " + failure);
        }
    }

    public static void main(String[] args) throws Exception {
        Object owner = VelnRuntime.timeCancelOwner();
        Object first = VelnRuntime.timeCancelTokenFrom(owner);
        Object second = VelnRuntime.timeCancelTokenFrom(owner);
        Object independent = VelnRuntime.timeCancelTokenFrom(VelnRuntime.timeCancelOwner());
        rejects(() -> VelnRuntime.timeCancel(first), "expected cancellation owner");
        rejects(() -> VelnRuntime.timeCancel(null), "expected cancellation owner");
        rejects(() -> VelnRuntime.timeCancelTokenFrom(first), "expected cancellation owner");
        rejects(() -> VelnRuntime.timeIsCancelled(owner), "expected cancellation token");
        require(Boolean.FALSE.equals(VelnRuntime.timeIsCancelled(first)), "invalid request changed state");

        java.util.concurrent.CountDownLatch start = new java.util.concurrent.CountDownLatch(1);
        java.util.concurrent.atomic.AtomicReference<Throwable> failure =
            new java.util.concurrent.atomic.AtomicReference<>();
        Thread observer = Thread.ofVirtual().start(() -> {
            try {
                start.await();
                long limit = System.nanoTime() + java.util.concurrent.TimeUnit.SECONDS.toNanos(5L);
                while (!Boolean.TRUE.equals(VelnRuntime.timeIsCancelled(first))) {
                    if (System.nanoTime() >= limit) throw new AssertionError("cancellation was not published");
                    Thread.onSpinWait();
                }
                require(Boolean.TRUE.equals(VelnRuntime.timeIsCancelled(second)), "projection lost publication");
                for (int i = 0; i < 1000; i++) {
                    require(Boolean.TRUE.equals(VelnRuntime.timeIsCancelled(first)), "cancellation reset");
                    require(Boolean.FALSE.equals(VelnRuntime.timeIsCancelled(independent)), "owners shared state");
                }
            } catch (Throwable error) {
                failure.compareAndSet(null, error);
            }
        });
        Thread[] writers = new Thread[4];
        for (int i = 0; i < writers.length; i++) {
            writers[i] = Thread.ofVirtual().start(() -> {
                try {
                    start.await();
                    for (int request = 0; request < 1000; request++) VelnRuntime.timeCancel(owner);
                } catch (Throwable error) {
                    failure.compareAndSet(null, error);
                }
            });
        }
        start.countDown();
        observer.join(10000L);
        require(!observer.isAlive(), "observer did not finish");
        for (Thread writer : writers) {
            writer.join(5000L);
            require(!writer.isAlive(), "cancellation request did not finish");
        }
        if (failure.get() != null) throw new AssertionError("concurrent capability boundary failed", failure.get());
        System.out.println("cancellation publication and host validation preserved");
    }
}
