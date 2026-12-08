import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.MappedByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.channels.FileLock;
import java.nio.channels.ReadableByteChannel;
import java.nio.channels.WritableByteChannel;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;

// Host integration: observe actual file bytes, size and native per-channel position.
// Companion tests own the API matrix. The wrapper below isolates exceptions before
// and after native mutation; it is not a production effect selector or a Veln fake.
public final class HostFilesystemTruncateHarness extends IoProviderHarnessSupport {
    private static final byte[] SEED = new byte[] { 'a', 'b', 'c', 'd', 'e', 'f' };

    private static java.lang.reflect.Field member(Object value, String name) throws Exception {
        java.lang.reflect.Field field = value.getClass().getDeclaredField(name);
        field.setAccessible(true);
        return field;
    }

    private static Object field(Object value, String name) throws Exception {
        return member(value, name).get(value);
    }

    private static Object value(Object result) {
        VelnRuntime.Result observed = (VelnRuntime.Result) result;
        require(observed.isOk(), "host setup failed: " + observed);
        return observed.value();
    }

    private static Object offset(Object at) {
        return VelnRuntime.adt("ByteOffset", new Object[] { at });
    }

    private static Object[] open(Object filesystem) throws Exception {
        return payloads(value(VelnRuntime.ioProviderDispatch3(
            "std::fs::Mutate", "open_write", filesystem,
            VelnRuntime.adt("Path::PortablePath", new Object[] { "sample.bin" }),
            VelnRuntime.adt("WriteMode::WriteMode", new Object[] {
                VelnRuntime.adt("CreateMode::Existing", new Object[0]), Boolean.FALSE
            })
        )));
    }

    private static Object host(Object[] view) throws Exception {
        return field(field(view[0], "resource"), "hostFile");
    }

    private static FileChannel channel(Object[] view) throws Exception {
        return (FileChannel) field(host(view), "channel");
    }

    private static Object truncate(Object[] view, Object at) {
        return VelnRuntime.ioProviderDispatch2("std::fs::Mutate", "truncate", view[5], offset(at));
    }

    private static void applied(Object[] view, long at) {
        Object outcome = truncate(view, Long.valueOf(at));
        require(outcome.toString().equals("Applied"), "native truncate failed: " + outcome);
    }

    private static void failure(Object outcome, String commit, String kind) throws Exception {
        require(outcome.toString().startsWith("MutationFailed("), "expected mutation failure: " + outcome);
        Object[] failed = payloads(outcome);
        require(failed[0].toString().equals(commit), "wrong mutation certainty: " + outcome);
        Object[] error = payloads(failed[1]);
        require(error[0].equals("truncate") && error[1].toString().equals(kind),
            "wrong truncate error: " + outcome);
    }

    private static Object seek(Object[] view, String origin, long at) {
        return VelnRuntime.ioProviderDispatch2("std::io::Seek", "seek", view[1],
            VelnRuntime.adt("SeekOrigin::" + origin, new Object[] {
                origin.equals("Start") ? offset(Long.valueOf(at)) : Long.valueOf(at)
            }));
    }

    private static void position(Object[] view, String origin, long at, long expected) {
        require(((Long) VelnRuntime.byteOffsetToInt(value(seek(view, origin, at)))).longValue() == expected,
            "wrong host cursor");
    }

    private static void rejectedSeek(Object[] view, String origin) throws Exception {
        VelnRuntime.Result result = (VelnRuntime.Result) seek(view, origin, 0L);
        require(!result.isOk(), "unknown/closed cursor recovered by " + origin);
        require(payloads(result.value())[1].toString().equals("InvalidResource"),
            "wrong unknown/closed seek rejection: " + result);
    }

    private static Object write(Object[] view) {
        Object bytes = value(VelnRuntime.byteChunkFromVisibleAsciiString("Z"));
        return VelnRuntime.ioProviderDispatch2("std::io::Write", "write", view[0], bytes);
    }

    private static void close(Object[] view) {
        require(VelnRuntime.ioProviderDispatch1("std::io::Close", "close", view[3])
            .toString().equals("Closed"), "host close failed");
    }

    private static void nativeTransition(Object filesystem, Path file) throws Exception {
        Files.write(file, SEED);
        Object[] view = open(filesystem);
        Object[] alias = payloads(value(VelnRuntime.ioProviderWriteFile(field(view[0], "resource"))));
        Object[] independent = open(filesystem);
        position(view, "Start", 10L, 10L);
        position(independent, "Start", 5L, 5L);
        // In particular, FileChannel.truncate(8) must not clamp the position to 8.
        applied(alias, 8L);
        require(channel(view).position() == 10L && channel(view).size() == 6L,
            "no-op truncate moved the native position or size");
        require(Arrays.equals(Files.readAllBytes(file), SEED), "no-op changed host bytes");
        applied(view, 3L);
        require(Arrays.equals(Files.readAllBytes(file), new byte[] { 'a', 'b', 'c' }),
            "native truncate lost the independently seeded prefix");
        require(channel(alias).position() == 3L && channel(independent).position() == 5L,
            "native truncate did not clamp only the target open");
        position(alias, "Current", 0L, 3L);
        position(independent, "Current", 0L, 5L);
        applied(alias, 0L);
        require(Files.size(file) == 0L && channel(view).position() == 0L
            && channel(independent).position() == 5L, "zero truncate changed the wrong native state");
        close(view);
        push("std::fs::Mutate");
        try { failure(truncate(alias, Long.valueOf(1L)), "No", "Closed"); }
        finally { VelnRuntime.popHandler(); }
        require(!channel(view).isOpen() && Files.size(file) == 0L, "closed truncate reopened a channel");
        rejectedSeek(alias, "Start");
        close(independent);
    }

    private static final class ObservedChannel extends FileChannel {
        final FileChannel delegate;
        boolean failSize;
        boolean failTruncate;
        boolean interruptTruncate;
        int truncateCalls;
        int writeCalls;
        int closeCalls;
        ObservedChannel(FileChannel delegate) { this.delegate = delegate; }
        public long position() throws IOException { return delegate.position(); }
        public FileChannel position(long at) throws IOException { delegate.position(at); return this; }
        public long size() throws IOException {
            if (failSize) throw new IOException("size failed before mutation");
            return delegate.size();
        }
        public FileChannel truncate(long size) throws IOException {
            truncateCalls += 1;
            if (interruptTruncate) Thread.currentThread().interrupt();
            try {
                delegate.truncate(size);
            } finally {
                if (!delegate.isOpen()) close();
            }
            if (failTruncate) throw new IOException("truncate failed after native mutation");
            return this;
        }
        public int write(ByteBuffer source) throws IOException { writeCalls += 1; return delegate.write(source); }
        protected void implCloseChannel() throws IOException { closeCalls += 1; delegate.close(); }
        public int read(ByteBuffer target) { throw new AssertionError("unexpected read"); }
        public int read(ByteBuffer target, long at) { throw new AssertionError("unexpected read"); }
        public int write(ByteBuffer source, long at) { throw new AssertionError("unexpected positional write"); }
        public long read(ByteBuffer[] targets, int at, int count) { throw new AssertionError("unexpected read"); }
        public long write(ByteBuffer[] sources, int at, int count) { throw new AssertionError("unexpected write"); }
        public void force(boolean metadata) { throw new AssertionError("unexpected sync"); }
        public long transferTo(long at, long count, WritableByteChannel target) { throw new AssertionError("unexpected transfer"); }
        public long transferFrom(ReadableByteChannel source, long at, long count) { throw new AssertionError("unexpected transfer"); }
        public MappedByteBuffer map(MapMode mode, long at, long size) { throw new AssertionError("unexpected map"); }
        public FileLock lock(long at, long size, boolean shared) { throw new AssertionError("unexpected lock"); }
        public FileLock tryLock(long at, long size, boolean shared) { throw new AssertionError("unexpected lock"); }
    }

    private static ObservedChannel observe(Object[] view) throws Exception {
        ObservedChannel channel = new ObservedChannel(channel(view));
        member(host(view), "channel").set(host(view), channel);
        return channel;
    }

    private static void exceptions(Object filesystem, Path file) throws Exception {
        Files.write(file, SEED);
        Object[] view = open(filesystem);
        ObservedChannel channel = observe(view);
        position(view, "Start", 5L, 5L);
        // Adapter-owned inputs must not narrow BigInteger or floating payloads.
        failure(truncate(view, Long.valueOf(-1L)), "No", "InvalidInput");
        failure(truncate(view, java.math.BigInteger.ONE.shiftLeft(64).add(java.math.BigInteger.ONE)),
            "No", "InvalidInput");
        failure(truncate(view, Double.valueOf(1.5)), "No", "InvalidInput");
        applied(view, Long.MAX_VALUE);
        require(channel.truncateCalls == 0 && channel.position() == 5L
            && Arrays.equals(Files.readAllBytes(file), SEED), "prevalidation attempted native mutation");
        channel.failSize = true;
        failure(truncate(view, Long.valueOf(3L)), "No", "Other");
        require(channel.truncateCalls == 0 && channel.position() == 5L
            && Arrays.equals(Files.readAllBytes(file), SEED), "pre-mutation failure changed host state");
        channel.failSize = false;
        position(view, "Current", 0L, 5L);
        channel.failTruncate = true;
        failure(truncate(view, Long.valueOf(3L)), "Unknown", "Other");
        require(channel.truncateCalls == 1 && channel.position() == 3L
            && Arrays.equals(Files.readAllBytes(file), new byte[] { 'a', 'b', 'c' }),
            "exception did not occur after the native shrink");
        require(Boolean.FALSE.equals(field(host(view), "cursorKnown")), "failed mutation left cursor known");
        rejectedSeek(view, "Current");
        rejectedSeek(view, "End");
        Object failedWrite = write(view);
        require(failedWrite.toString().startsWith("WriteFailed(Known(ByteCount(0)), Error(write, InvalidResource"),
            "unknown cursor accepted sequential write: " + failedWrite);
        require(channel.writeCalls == 0, "unknown-cursor rejection reached native write");
        position(view, "Start", 1L, 1L);
        require(write(view).toString().equals("Written(ByteCount(1))"), "absolute recovery did not allow write");
        require(Arrays.equals(Files.readAllBytes(file), new byte[] { 'a', 'Z', 'c' }),
            "recovered write did not use the restored native position");
        close(view);
        require(channel.closeCalls == 1, "explicit close did not release exactly once");
        rejectedSeek(view, "Start");
    }

    private static void interruptedNativeTruncate(Object filesystem, Path file) throws Exception {
        Files.write(file, SEED);
        Object[] view = open(filesystem);
        ObservedChannel channel = observe(view);
        position(view, "Start", 5L, 5L);
        // Interrupt at the native truncate boundary, after the size precheck.
        channel.interruptTruncate = true;
        Object outcome;
        try { outcome = truncate(view, Long.valueOf(3L)); }
        finally { require(Thread.interrupted(), "native truncate swallowed interrupt status"); }
        failure(outcome, "Unknown", "Other");
        require(outcome.toString().contains("ClosedByInterruptException") && !channel.isOpen(),
            "native truncate did not exercise JDK channel invalidation");
        require(Arrays.equals(Files.readAllBytes(file), SEED), "pre-interrupted native truncate changed seed");
        rejectedSeek(view, "Start");
        push("std::fs::Mutate");
        try { failure(truncate(view, Long.valueOf(1L)), "No", "Closed"); }
        finally { VelnRuntime.popHandler(); }
        require(write(view).toString().startsWith("WriteFailed(Known(ByteCount(0)), Error(write, Closed"),
            "interrupted channel accepted a sequential write");
        require(!channel.isOpen() && channel.truncateCalls == 1
            && Arrays.equals(Files.readAllBytes(file), SEED), "closed recovery reopened or mutated file");
        close(view);
    }

    public static void main(String[] args) throws Exception {
        Path root = Files.createTempDirectory("veln-host-truncate");
        Path file = root.resolve("sample.bin");
        Object[] retained;
        ObservedChannel retainedChannel;
        try {
            push("std::io_provider::Scope");
            try {
                Object filesystem = value(VelnRuntime.fsSystemOpen(VelnRuntime.fsPath(root.toString())));
                nativeTransition(filesystem, file);
                exceptions(filesystem, file);
                interruptedNativeTruncate(filesystem, file);
                Files.write(file, SEED);
                retained = open(filesystem);
                retainedChannel = observe(retained);
            } finally {
                VelnRuntime.popHandler();
            }
            require(!retainedChannel.isOpen() && retainedChannel.closeCalls == 1,
                "normal owner exit did not release its captured channel exactly once");
            push("std::io_provider::Scope");
            push("std::fs::Mutate");
            try { failure(truncate(retained, Long.valueOf(1L)), "No", "InvalidResource"); }
            finally { VelnRuntime.popHandler(); VelnRuntime.popHandler(); }
            require(retainedChannel.truncateCalls == 0 && !retainedChannel.isOpen()
                && Arrays.equals(Files.readAllBytes(file), SEED), "retained truncate mutated or reopened file");
        } finally {
            Files.deleteIfExists(file);
            Files.deleteIfExists(root);
        }
    }
}
