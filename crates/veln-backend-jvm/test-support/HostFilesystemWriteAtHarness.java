import java.nio.channels.FileChannel;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;

// Host integration contract: actual positional transfers must preserve the native
// channel position, including through projected aliases. Expected bytes come from
// an independent seed and the reported prefix, never from a host gap assumption.
public final class HostFilesystemWriteAtHarness extends IoProviderHarnessSupport {
    private static final byte[] SEED = new byte[] { 'a', 'b', 'c', 'd', 'e', 'f' };
    private static final byte[] INPUT = new byte[] { 'X', 'Y' };

    private static Object field(Object value, String name) throws Exception {
        java.lang.reflect.Field member = value.getClass().getDeclaredField(name);
        member.setAccessible(true);
        return member.get(value);
    }

    private static Object value(Object result) {
        VelnRuntime.Result observed = (VelnRuntime.Result) result;
        require(observed.isOk(), "host setup failed: " + observed);
        return observed.value();
    }

    private static Object offset(long offset) {
        return VelnRuntime.adt("ByteOffset", new Object[] { Long.valueOf(offset) });
    }

    private static Object chunk(String text) {
        return value(VelnRuntime.byteChunkFromVisibleAsciiString(text));
    }

    private static Object[] open(Object filesystem) throws Exception {
        Object name = VelnRuntime.adt("Path::PortablePath", new Object[] { "sample.bin" });
        Object mode = VelnRuntime.adt("WriteMode::WriteMode", new Object[] {
            VelnRuntime.adt("CreateMode::Existing", new Object[0]), Boolean.FALSE
        });
        return payloads(value(VelnRuntime.ioProviderDispatch3(
            "std::fs::Mutate", "open_write", filesystem, name, mode
        )));
    }

    private static Object writeAt(Object writerAt, long at, String text) {
        return VelnRuntime.ioProviderDispatch3(
            "std::io::WriteAt", "write_at", writerAt, offset(at), chunk(text)
        );
    }

    private static long count(Object outcome, int bound) throws Exception {
        require(outcome.toString().contains("Written("), "host transfer failed: " + outcome);
        long count = ((Long) VelnRuntime.byteCountToInt(payloads(outcome)[0])).longValue();
        require(count >= 0L && count <= bound, "host transfer reported an out-of-bounds count");
        return count;
    }

    private static void failure(Object outcome, String progress, String kind, String operation)
        throws Exception {
        require(outcome.toString().contains("WriteFailed("), "expected typed failure: " + outcome);
        Object[] failed = payloads(outcome);
        require(failed[0].toString().contains(progress + "("), "wrong progress certainty: " + outcome);
        require(((Long) VelnRuntime.byteCountToInt(payloads(failed[0])[0])).longValue() == 0L,
            "host failure fabricated a confirmed prefix");
        Object[] error = payloads(failed[1]);
        require(error[0].equals(operation), "wrong error operation: " + outcome);
        require(error[1].toString().equals(kind), "wrong error kind: " + outcome);
    }

    private static void seek(Object seeker, long at) {
        value(VelnRuntime.ioProviderDispatch2(
            "std::io::Seek", "seek", seeker,
            VelnRuntime.adt("SeekOrigin::Start", new Object[] { offset(at) })
        ));
    }

    private static void cursor(Object seeker, long expected) {
        Object observed = value(VelnRuntime.ioProviderDispatch2(
            "std::io::Seek", "seek", seeker,
            VelnRuntime.adt("SeekOrigin::Current", new Object[] { Long.valueOf(0L) })
        ));
        require(((Long) VelnRuntime.byteOffsetToInt(observed)).longValue() == expected,
            "alias observed a changed sequential cursor");
    }

    private static void close(Object closer) {
        Object outcome = VelnRuntime.ioProviderDispatch1("std::io::Close", "close", closer);
        require(outcome.toString().equals("Closed"), "host close failed: " + outcome);
    }

    private static FileChannel channel(Object[] view) throws Exception {
        return (FileChannel) field(field(field(view[2], "resource"), "hostWrite"), "channel");
    }

    private static void positionalTransfer(Object filesystem, Path file, int at) throws Exception {
        Files.write(file, SEED);
        Object[] view = open(filesystem);
        Object[] alias = payloads(value(VelnRuntime.ioProviderWriteFile(field(view[2], "resource"))));
        FileChannel channel = channel(view);
        seek(view[1], 4L);
        int committed = 0;
        byte[] observed = SEED.clone();
        for (int attempt = 0; attempt < 4 && committed < INPUT.length; attempt += 1) {
            int position = at + committed;
            int written = (int) count(writeAt(view[2], position, "XY".substring(committed)),
                INPUT.length - committed);
            byte[] before = observed;
            observed = Files.readAllBytes(file);
            int expectedLength = written == 0 ? before.length : Math.max(before.length, position + written);
            require(observed.length == expectedLength, "positional write extended by the wrong count");
            for (int index = 0; index < before.length; index += 1) {
                byte expected = index >= position && index < position + written
                    ? INPUT[committed + index - position] : before[index];
                require(observed[index] == expected, "positional write changed an unreported byte");
            }
            for (int index = 0; index < written; index += 1) {
                require(observed[position + index] == INPUT[committed + index],
                    "positional write lost its reported prefix");
            }
            // Deliberately do not inspect a newly introduced beyond-EOF gap.
            require(channel.position() == 4L, "positional write moved the native channel position");
            cursor(alias[1], 4L);
            committed += written; // Only the caller retries a short write's remaining suffix.
        }
        require(committed == INPUT.length, "host writes did not complete the bounded fixture");

        int sequential = (int) count(VelnRuntime.ioProviderDispatch2(
            "std::io::Write", "write", alias[0], chunk("Z")
        ), 1);
        require(sequential == 1, "one-byte host sequential write made no progress");
        byte[] composed = observed.clone();
        composed[4] = 'Z';
        require(Arrays.equals(Files.readAllBytes(file), composed),
            "sequential alias write did not start at the preserved position");
        require(channel.position() == 4L + sequential, "sequential write advanced by the wrong count");
        cursor(view[1], 4L + sequential);
        close(alias[3]);
    }

    private static void rejectedTransfers(Object filesystem, Path file) throws Exception {
        Files.write(file, SEED);
        Object[] view = open(filesystem);
        FileChannel channel = channel(view);
        seek(view[1], 4L);
        failure(writeAt(view[2], -1L, "XY"), "Known", "InvalidInput", "write_at");
        require(channel.position() == 4L && channel.size() == SEED.length,
            "negative positional write changed native position or size");
        require(Arrays.equals(Files.readAllBytes(file), SEED), "negative positional write changed bytes");
        close(view[3]);
        // An unrelated active frame has no operation provider: selecting it would
        // fail instead of yielding the closed original host resource's outcome.
        push("std::io::WriteAt");
        try {
            failure(writeAt(view[2], 1L, "XY"), "Known", "Closed", "write_at");
        } finally {
            VelnRuntime.popHandler();
        }
        require(!channel.isOpen(), "closed request reopened its channel");
        require(Arrays.equals(Files.readAllBytes(file), SEED), "closed positional write changed bytes");
    }

    private static void interruptedTransfer(Object filesystem, Path file) throws Exception {
        Files.write(file, SEED);
        Object[] view = open(filesystem);
        FileChannel channel = channel(view);
        seek(view[1], 4L);
        Object outcome;
        // Exercise a genuine host failure, not a scripted provider: the JDK's
        // interruptible FileChannel closes when a pre-interrupted caller writes.
        Thread.currentThread().interrupt();
        try {
            outcome = writeAt(view[2], 1L, "XY");
        } finally {
            require(Thread.interrupted(), "host transfer swallowed the interrupt status");
        }
        failure(outcome, "Unknown", "Other", "write_at");
        require(outcome.toString().contains("ClosedByInterruptException"),
            "host test did not exercise an interrupted transfer");
        require(!channel.isOpen(), "interrupted host channel remained open");
        require(Arrays.equals(Files.readAllBytes(file), SEED),
            "pre-interrupted transfer changed the seed before the JDK rejected it");
        failure(writeAt(view[2], 1L, "XY"), "Known", "Closed", "write_at");
        failure(VelnRuntime.ioProviderDispatch2("std::io::Write", "write", view[0], chunk("Z")),
            "Known", "Closed", "write");
        VelnRuntime.Result seek = (VelnRuntime.Result) VelnRuntime.ioProviderDispatch2(
            "std::io::Seek", "seek", view[1],
            VelnRuntime.adt("SeekOrigin::Current", new Object[] { Long.valueOf(0L) })
        );
        require(!seek.isOk(), "seeker remained usable after its shared channel closed");
        close(view[3]);
        require(Arrays.equals(Files.readAllBytes(file), SEED), "invalidated view changed bytes");
    }

    public static void main(String[] args) throws Exception {
        Path root = Files.createTempDirectory("veln-host-write-at");
        Path file = root.resolve("sample.bin");
        push("std::io_provider::Scope");
        try {
            Object filesystem = value(VelnRuntime.fsSystemOpen(VelnRuntime.fsPath(root.toString())));
            positionalTransfer(filesystem, file, 1);
            positionalTransfer(filesystem, file, 6);
            positionalTransfer(filesystem, file, 9);
            rejectedTransfers(filesystem, file);
            interruptedTransfer(filesystem, file);
        } finally {
            VelnRuntime.popHandler();
            Files.deleteIfExists(file);
            Files.deleteIfExists(root);
        }
    }
}
