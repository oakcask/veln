import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.channels.FileLock;
import java.nio.channels.ReadableByteChannel;
import java.nio.channels.WritableByteChannel;
import java.nio.MappedByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;

// Host integration: read-only access, actual FileChannel position, native
// positional transfers and interruption cannot be established by a Veln fake.
public final class HostFilesystemReadHarness extends IoProviderHarnessSupport {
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

    private static Object offset(long at) {
        return VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(at) });
    }

    private static Object maximum(long count) {
        return VelnRuntime.adt("ByteCount", new Object[] { Long.valueOf(count) });
    }

    private static Object open(Object filesystem, String name) {
        return VelnRuntime.ioProviderDispatch2("std::fs::Read", "open_read", filesystem,
            VelnRuntime.adt("Path::PortablePath", new Object[] { name }));
    }

    private static Object[] open(Object filesystem) throws Exception {
        return payloads(value(open(filesystem, "sample.bin")));
    }

    private static Object read(Object reader, long count) {
        return VelnRuntime.ioProviderDispatch2("std::io::Read", "read", reader, maximum(count));
    }

    private static Object readAt(Object reader, long at, long count) {
        return VelnRuntime.ioProviderDispatch3("std::io::ReadAt", "read_at", reader, offset(at), maximum(count));
    }

    private static Object host(Object[] view) throws Exception {
        return field(field(view[0], "resource"), "hostFile");
    }

    private static FileChannel channel(Object[] view) throws Exception {
        return (FileChannel) field(host(view), "channel");
    }

    private static Object seek(Object seeker, String origin, long at) {
        return VelnRuntime.ioProviderDispatch2("std::io::Seek", "seek", seeker,
            VelnRuntime.adt("SeekOrigin::" + origin, new Object[] {
                origin.equals("Start") ? offset(at) : Long.valueOf(at)
            }));
    }

    private static void position(Object seeker, String origin, long at, long expected) {
        require(((Long) VelnRuntime.byteOffsetToInt(value(seek(seeker, origin, at)))).longValue() == expected,
            "wrong host cursor");
    }

    private static void bytes(Object chunk, String expected) {
        Object observed = value(VelnRuntime.byteChunkToVisibleAsciiString(chunk));
        require(observed.equals(expected), "wrong delivered bytes: " + observed);
    }

    private static void data(Object outcome, String expected) throws Exception {
        require(outcome.toString().startsWith("Data("), "expected host data: " + outcome);
        bytes(payloads(outcome)[0], expected);
    }

    private static void end(Object outcome) {
        require(outcome.toString().equals("End"), "expected clean end: " + outcome);
    }

    private static void error(Object error, String operation, String kind) throws Exception {
        Object[] fields = payloads(error);
        require(fields[0].equals(operation) && fields[1].toString().equals(kind),
            "wrong host error: " + error);
    }

    private static void failedResult(Object result, String operation, String kind) throws Exception {
        VelnRuntime.Result observed = (VelnRuntime.Result) result;
        require(!observed.isOk(), "expected failed host result: " + result);
        error(observed.value(), operation, kind);
    }

    private static void failure(Object outcome, String operation, String kind,
        String certainty, long prefix, String delivered) throws Exception {
        require(outcome.toString().startsWith("ReadFailed("), "expected host failure: " + outcome);
        Object[] parts = payloads(outcome);
        bytes(parts[0], delivered);
        require(parts[1].toString().startsWith(certainty + "("), "wrong certainty: " + outcome);
        require(((Long) VelnRuntime.byteCountToInt(payloads(parts[1])[0])).longValue() == prefix,
            "wrong confirmed prefix: " + outcome);
        error(parts[2], operation, kind);
    }

    private static void close(Object closer) {
        require(VelnRuntime.ioProviderDispatch1("std::io::Close", "close", closer).toString().equals("Closed"),
            "host close failed");
    }

    private static void nativeReads(Object filesystem, Path file) throws Exception {
        Object[] view = open(filesystem);
        Object[] alias = payloads(value(VelnRuntime.ioProviderReadFile(field(view[0], "resource"))));
        Object[] independent = open(filesystem);
        FileChannel channel = channel(view);
        require(channel.position() == 0L && channel(independent).position() == 0L,
            "independent open did not start at zero");
        try {
            channel.write(ByteBuffer.wrap(new byte[] { 'X' }));
            throw new AssertionError("read-only open permitted a native write");
        } catch (java.nio.channels.NonWritableChannelException expected) {
            // Access mode, not just facade typing, must forbid writes.
        }
        data(read(view[0], 2L), "ab");
        require(channel.position() == 2L, "sequential read did not consume its actual count");
        data(read(independent[0], 1L), "a");
        require(channel.position() == 2L && channel(independent).position() == 1L,
            "independent opens shared a cursor");
        data(readAt(alias[2], 1L, 2L), "bc");
        data(readAt(alias[2], 4L, 9L), "ef");
        end(readAt(alias[2], 6L, 2L));
        end(readAt(alias[2], 9L, 2L));
        require(channel.position() == 2L, "positional read moved native position");
        position(alias[1], "Current", 0L, 2L);
        data(read(alias[0], 2L), "cd");
        position(view[1], "End", -1L, 5L);
        data(read(view[0], 4L), "f");
        end(read(alias[0], 1L));
        position(view[1], "Start", 9L, 9L);
        end(read(view[0], 1L));
        require(channel.position() == 9L && channel.size() == 6L,
            "beyond-end read changed position or size");
        failure(readAt(alias[2], -1L, 2L), "read_at", "InvalidInput", "Known", 0L, "");
        require(channel.position() == 9L, "negative offset changed position");
        close(view[3]);
        push("std::io::Read");
        push("std::io::ReadAt");
        try {
            failure(read(alias[0], 1L), "read", "Closed", "Known", 0L, "");
            failure(readAt(alias[2], 1L, 2L), "read_at", "Closed", "Known", 0L, "");
        } finally {
            VelnRuntime.popHandler();
            VelnRuntime.popHandler();
        }
        require(!channel.isOpen(), "explicit close did not close native channel");
        data(read(independent[0], 1L), "b");
        close(independent[3]);
        require(Arrays.equals(Files.readAllBytes(file), SEED), "read path changed file bytes");
    }

    // Test-only boundary adapter. Every transfer still uses the real seeded
    // channel; it exposes a short result or an exception after a proven prefix.
    private static final class ObservedChannel extends FileChannel {
        final FileChannel delegate;
        boolean fail;
        int sequentialCalls;
        int positionalCalls;
        int positionChanges;
        ObservedChannel(FileChannel delegate) { this.delegate = delegate; }
        private int transfer(ByteBuffer target, long at, boolean positional) throws IOException {
            if (positional) positionalCalls += 1; else sequentialCalls += 1;
            int limit = target.limit();
            target.limit(Math.min(limit, target.position() + (fail ? 1 : 2)));
            int count;
            try { count = positional ? delegate.read(target, at) : delegate.read(target); }
            finally { target.limit(limit); }
            if (fail) throw new IOException("observed failure after delivered prefix");
            return count;
        }
        public int read(ByteBuffer target) throws IOException { return transfer(target, 0L, false); }
        public int read(ByteBuffer target, long at) throws IOException { return transfer(target, at, true); }
        public long position() throws IOException { return delegate.position(); }
        public FileChannel position(long at) throws IOException { positionChanges += 1; delegate.position(at); return this; }
        public long size() throws IOException { return delegate.size(); }
        protected void implCloseChannel() throws IOException { delegate.close(); }
        public int write(ByteBuffer source) { throw new AssertionError("unexpected write"); }
        public int write(ByteBuffer source, long at) { throw new AssertionError("unexpected write"); }
        public long read(ByteBuffer[] targets, int at, int count) { throw new AssertionError("unexpected scatter read"); }
        public long write(ByteBuffer[] sources, int at, int count) { throw new AssertionError("unexpected write"); }
        public FileChannel truncate(long size) { throw new AssertionError("unexpected truncate"); }
        public void force(boolean metadata) { throw new AssertionError("unexpected sync"); }
        public long transferTo(long at, long count, WritableByteChannel target) { throw new AssertionError("unexpected transfer"); }
        public long transferFrom(ReadableByteChannel source, long at, long count) { throw new AssertionError("unexpected transfer"); }
        public MappedByteBuffer map(MapMode mode, long at, long size) { throw new AssertionError("unexpected map"); }
        public FileLock lock(long at, long size, boolean shared) { throw new AssertionError("unexpected lock"); }
        public FileLock tryLock(long at, long size, boolean shared) { throw new AssertionError("unexpected lock"); }
    }

    private static void observedFailures(Object filesystem, Path file) throws Exception {
        Object[] view = open(filesystem);
        ObservedChannel channel = new ObservedChannel(channel(view));
        member(host(view), "channel").set(host(view), channel);
        // The host buffer has an int-sized capacity. Reject an unrepresentable
        // maximum before allocation or any native transfer, without narrowing it.
        failure(read(view[0], 2147483648L), "read", "InvalidInput", "Known", 0L, "");
        failure(readAt(view[2], 0L, 2147483648L), "read_at", "InvalidInput", "Known", 0L, "");
        require(channel.sequentialCalls == 0 && channel.positionalCalls == 0,
            "unrepresentable host read maximum attempted a transfer");
        data(read(view[0], 5L), "ab");
        require(channel.sequentialCalls == 1 && channel.position() == 2L, "short read retried or advanced incorrectly");
        data(readAt(view[2], 3L, 3L), "de");
        require(channel.positionalCalls == 1 && channel.positionChanges == 0 && channel.position() == 2L,
            "positional short read retried or emulated by seek");
        channel.fail = true;
        failure(readAt(view[2], 4L, 2L), "read_at", "Other", "Unknown", 1L, "e");
        require(channel.positionalCalls == 2 && channel.position() == 2L,
            "failed positional read moved cursor or retried");
        position(view[1], "Current", 0L, 2L);
        failure(read(view[0], 2L), "read", "Other", "Unknown", 1L, "c");
        require(channel.sequentialCalls == 2 && channel.position() == 3L, "failed sequential read retried");
        failedResult(seek(view[1], "Current", 0L), "seek", "InvalidResource");
        failedResult(seek(view[1], "End", 0L), "seek", "InvalidResource");
        failure(read(view[0], 1L), "read", "InvalidResource", "Known", 0L, "");
        require(channel.sequentialCalls == 2, "unknown-cursor rejection attempted transfer");
        channel.fail = false;
        data(readAt(view[2], 0L, 1L), "a");
        failedResult(seek(view[1], "Current", 0L), "seek", "InvalidResource");
        position(view[1], "Start", 4L, 4L);
        data(read(view[0], 1L), "e");
        require(Arrays.equals(Files.readAllBytes(file), SEED), "failed read changed file bytes");
        close(view[3]);
    }

    private static void interrupted(Object filesystem, boolean positional) throws Exception {
        Object[] view = open(filesystem);
        FileChannel channel = channel(view);
        Object outcome;
        Thread.currentThread().interrupt();
        try {
            outcome = positional ? readAt(view[2], 1L, 2L) : read(view[0], 2L);
        } finally {
            require(Thread.interrupted(), "host read swallowed interrupt status");
        }
        failure(outcome, positional ? "read_at" : "read", "Other", "Unknown", 0L, "");
        require(outcome.toString().contains("ClosedByInterruptException"), "did not exercise native interruption");
        require(!channel.isOpen(), "interrupted read did not close channel");
        failure(read(view[0], 1L), "read", "Closed", "Known", 0L, "");
        failure(readAt(view[2], 0L, 1L), "read_at", "Closed", "Known", 0L, "");
        require(!((VelnRuntime.Result) seek(view[1], "Start", 0L)).isOk(), "closed channel recovered by seek");
        close(view[3]);
    }

    public static void main(String[] args) throws Exception {
        Path root = Files.createTempDirectory("veln-host-read");
        Path file = root.resolve("sample.bin");
        Files.write(file, SEED);
        Object[] retained = null;
        push("std::io_provider::Scope");
        try {
            Object filesystem = VelnRuntime.fsReadOnly(value(VelnRuntime.fsSystemOpen(VelnRuntime.fsPath(root.toString()))));
            Object owner = field(filesystem, "owner");
            Object[] existing = open(filesystem);
            java.util.Map<Long, Object> before = new java.util.HashMap<Long, Object>(resources(owner));
            failedResult(open(filesystem, "missing.bin"), "open_read", "NotFound");
            failedResult(open(filesystem, "."), "open_read", "IsDirectory");
            require(resources(owner).equals(before), "failed open changed registry identities");
            require(!Files.exists(root.resolve("missing.bin")), "failed read-only open created a file");
            data(read(existing[0], 1L), "a");
            close(existing[3]);
            nativeReads(filesystem, file);
            observedFailures(filesystem, file);
            interrupted(filesystem, false);
            interrupted(filesystem, true);
            retained = open(filesystem);
        } finally {
            VelnRuntime.popHandler();
        }
        require(!channel(retained).isOpen(), "normal owner exit leaked read channel");
        failure(read(retained[0], 1L), "read", "InvalidResource", "Known", 0L, "");
        failure(readAt(retained[2], 0L, 1L), "read_at", "InvalidResource", "Known", 0L, "");
        require(Arrays.equals(Files.readAllBytes(file), SEED), "host reads changed seed bytes or length");
        try (java.util.stream.Stream<Path> names = Files.list(root)) {
            require(names.count() == 1L, "host reads changed namespace");
        }
        Files.delete(file);
        Files.delete(root);
    }
}
