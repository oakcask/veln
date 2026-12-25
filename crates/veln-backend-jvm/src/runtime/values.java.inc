    public static final Unit UNIT = new Unit();

    private VelnRuntime() {}

    public static final class Unit {
        private Unit() {}

        @Override
        public String toString() {
            return "()";
        }
    }

    public static final class PathValue {
        private final java.nio.file.Path value;

        private PathValue(java.nio.file.Path value) {
            this.value = value;
        }

        private java.nio.file.Path asNioPath() {
            return value;
        }

        @Override
        public boolean equals(Object other) {
            if (!(other instanceof PathValue)) {
                return false;
            }
            return value.equals(((PathValue) other).value);
        }

        @Override
        public int hashCode() {
            return value.hashCode();
        }

        @Override
        public String toString() {
            return value.toString();
        }
    }

    public static final class Result {
        private final boolean ok;
        private final Object value;

        private Result(boolean ok, Object value) {
            this.ok = ok;
            this.value = value;
        }

        public static Result ok(Object value) {
            return new Result(true, freezeValue(value));
        }

        public static Result err(Object value) {
            return new Result(false, freezeValue(value));
        }

        public boolean isOk() {
            return ok;
        }

        public Object value() {
            return value;
        }

        @Override
        public String toString() {
            return ok ? "Ok(" + format(value) + ")" : "Err(" + format(value) + ")";
        }
    }

    public static final class Option {
        private final boolean some;
        private final Object value;

        private Option(boolean some, Object value) {
            this.some = some;
            this.value = value;
        }

        public static Option some(Object value) {
            return new Option(true, freezeValue(value));
        }

        public static Option none() {
            return new Option(false, null);
        }

        @Override
        public String toString() {
            return some ? "Some(" + format(value) + ")" : "None";
        }
    }

    private static final class JoinErrorValue {
        private final String message;
        private final java.util.List<Throwable> relatedFailures;

        private JoinErrorValue(String message, java.util.List<Throwable> relatedFailures) {
            this.message = message;
            this.relatedFailures = new java.util.ArrayList<Throwable>(relatedFailures);
        }

        @Override
        public String toString() {
            return message;
        }
    }

    public static final class ListValue {
        private final boolean cons;
        private final Object head;
        private final Object tail;

        private ListValue(boolean cons, Object head, Object tail) {
            this.cons = cons;
            this.head = head;
            this.tail = tail;
        }

        public static ListValue nil() {
            return new ListValue(false, null, null);
        }

        public static ListValue cons(Object head, Object tail) {
            return new ListValue(true, freezeValue(head), freezeValue(tail));
        }

        @Override
        public String toString() {
            return cons ? "Cons(" + format(head) + ", " + format(tail) + ")" : "Nil";
        }
    }

    public static java.util.ArrayList<Object> moduleValueBuilder() {
        return new java.util.ArrayList<Object>();
    }

    public static void moduleValuePush(java.util.ArrayList<Object> values, Object value) {
        values.add(value);
    }

    private static Object moduleValuePop(java.util.ArrayList<Object> values) {
        return values.remove(values.size() - 1);
    }

    public static void moduleValueString(java.util.ArrayList<Object> values, int chunkCount) {
        String[] chunks = new String[chunkCount];
        int length = 0;
        for (int index = chunkCount - 1; index >= 0; index -= 1) {
            String chunk = (String) moduleValuePop(values);
            chunks[index] = chunk;
            length += chunk.length();
        }
        StringBuilder complete = new StringBuilder(length);
        for (int index = 0; index < chunks.length; index += 1) {
            complete.append(chunks[index]);
        }
        values.add(complete.toString());
    }

    public static void moduleValueNegate(java.util.ArrayList<Object> values) {
        values.add(negate(moduleValuePop(values)));
    }

    public static void moduleValueOk(java.util.ArrayList<Object> values) {
        values.add(new Result(true, moduleValuePop(values)));
    }

    public static void moduleValueErr(java.util.ArrayList<Object> values) {
        values.add(new Result(false, moduleValuePop(values)));
    }

    public static void moduleValueSome(java.util.ArrayList<Object> values) {
        values.add(new Option(true, moduleValuePop(values)));
    }

    public static void moduleValueListCons(java.util.ArrayList<Object> values) {
        Object tail = moduleValuePop(values);
        Object head = moduleValuePop(values);
        values.add(new ListValue(true, head, tail));
    }

    public static void moduleValueRecord(java.util.ArrayList<Object> values, int fieldCount) {
        java.util.LinkedHashMap<String, Object> fields =
            new java.util.LinkedHashMap<String, Object>();
        String[] names = new String[fieldCount];
        Object[] fieldValues = new Object[fieldCount];
        for (int index = fieldCount - 1; index >= 0; index -= 1) {
            fieldValues[index] = moduleValuePop(values);
            names[index] = (String) moduleValuePop(values);
        }
        for (int index = 0; index < fieldCount; index += 1) {
            fields.put(names[index], fieldValues[index]);
        }
        values.add(java.util.Collections.unmodifiableMap(fields));
    }

    public static void moduleValueAdt(
        java.util.ArrayList<Object> values,
        String name,
        int payloadCount
    ) {
        Object[] payloads = new Object[payloadCount];
        for (int index = payloadCount - 1; index >= 0; index -= 1) {
            payloads[index] = moduleValuePop(values);
        }
        values.add(new Adt(name, payloads));
    }

    public static Object moduleValueFinish(java.util.ArrayList<Object> values) {
        if (values.size() != 1) {
            throw new IllegalStateException("invalid module value materialization stack");
        }
        return values.get(0);
    }

    public static final class Adt {
        private final String name;
        private final Object[] payloads;

        private Adt(String name, Object[] payloads) {
            this.name = name;
            this.payloads = payloads;
        }

        @Override
        public String toString() {
            String leaf = name;
            int separator = leaf.lastIndexOf("::");
            if (separator >= 0) {
                leaf = leaf.substring(separator + 2);
            }
            if (payloads.length == 0) {
                return leaf;
            }
            StringBuilder out = new StringBuilder();
            out.append(leaf).append("(");
            for (int index = 0; index < payloads.length; index += 1) {
                if (index > 0) {
                    out.append(", ");
                }
                out.append(format(payloads[index]));
            }
            out.append(")");
            return out.toString();
        }
    }

    public static final class ContractFailure extends RuntimeException {
        public final String clause;
        public final String predicate;
        public final String function;
        public final String blame;
        public final String nodeId;
        public final String sourceFile;
        public final int startLine;
        public final int startColumn;
        public final int endLine;
        public final int endColumn;

        private ContractFailure(
            String clause,
            String predicate,
            String function,
            String blame,
            String nodeId,
            String sourceFile,
            int startLine,
            int startColumn,
            int endLine,
            int endColumn
        ) {
            super("contract failure: "
                + clause
                + " `"
                + predicate
                + "` in `"
                + function
                + "` blame "
                + blame
                + " at "
                + sourceFile
                + " "
                + nodeId);
            this.clause = clause;
            this.predicate = predicate;
            this.function = function;
            this.blame = blame;
            this.nodeId = nodeId;
            this.sourceFile = sourceFile;
            this.startLine = startLine;
            this.startColumn = startColumn;
            this.endLine = endLine;
            this.endColumn = endColumn;
        }
    }

    public static class RuntimeFailure extends RuntimeException {
        private final Object diagnosticOrigin;
        private boolean containsHttp2Cleanup;
        private volatile boolean publishedTaskFailure;

        protected RuntimeFailure(String message) {
            super(legacyTransportFailureMessage(message, null));
            this.diagnosticOrigin = new Object();
        }

        protected RuntimeFailure(String message, Throwable cause) {
            super(legacyTransportFailureMessage(message, cause), cause);
            this.diagnosticOrigin = new Object();
        }

        private RuntimeFailure(RuntimeFailure original) {
            super(original.getMessage(), original.getCause());
            this.diagnosticOrigin = original.diagnosticOrigin;
            this.containsHttp2Cleanup = original.containsHttp2Cleanup;
            setStackTrace(original.getStackTrace());
            for (Throwable related : original.getSuppressed()) {
                addSuppressed(related);
            }
        }

        private RuntimeFailure copyForHttp2Unwind() {
            // Preserve the concrete diagnostic data, not just the message.
            if (this instanceof LocatedOperatorFailure operator) {
                return new LocatedOperatorFailure(operator);
            }
            if (this instanceof TransportFailure transport) {
                return new TransportFailure(transport);
            }
            if (this instanceof TaskCancellationFailure cancellation) {
                return new TaskCancellationFailure(cancellation);
            }
            return new RuntimeFailure(this);
        }
    }

    private static final class LocatedOperatorFailure extends RuntimeFailure {
        private final String id;
        private final String operator;
        private final long actual;
        private final String sourceFile;
        private final int operandStartLine;
        private final int operandStartColumn;
        private final int operandStartOffset;
        private final int operandEndLine;
        private final int operandEndColumn;
        private final int operandEndOffset;
        private final int operationStartLine;
        private final int operationStartColumn;
        private final int operationStartOffset;
        private final int operationEndLine;
        private final int operationEndColumn;
        private final int operationEndOffset;

        private LocatedOperatorFailure(LocatedOperatorFailure original) {
            super(original);
            this.id = original.id;
            this.operator = original.operator;
            this.actual = original.actual;
            this.sourceFile = original.sourceFile;
            this.operandStartLine = original.operandStartLine;
            this.operandStartColumn = original.operandStartColumn;
            this.operandStartOffset = original.operandStartOffset;
            this.operandEndLine = original.operandEndLine;
            this.operandEndColumn = original.operandEndColumn;
            this.operandEndOffset = original.operandEndOffset;
            this.operationStartLine = original.operationStartLine;
            this.operationStartColumn = original.operationStartColumn;
            this.operationStartOffset = original.operationStartOffset;
            this.operationEndLine = original.operationEndLine;
            this.operationEndColumn = original.operationEndColumn;
            this.operationEndOffset = original.operationEndOffset;
        }

        private LocatedOperatorFailure(
            String id,
            String message,
            String operator,
            long actual,
            String sourceFile,
            int operandStartLine,
            int operandStartColumn,
            int operandStartOffset,
            int operandEndLine,
            int operandEndColumn,
            int operandEndOffset,
            int operationStartLine,
            int operationStartColumn,
            int operationStartOffset,
            int operationEndLine,
            int operationEndColumn,
            int operationEndOffset
        ) {
            super(message);
            this.id = id;
            this.operator = operator;
            this.actual = actual;
            this.sourceFile = sourceFile;
            this.operandStartLine = operandStartLine;
            this.operandStartColumn = operandStartColumn;
            this.operandStartOffset = operandStartOffset;
            this.operandEndLine = operandEndLine;
            this.operandEndColumn = operandEndColumn;
            this.operandEndOffset = operandEndOffset;
            this.operationStartLine = operationStartLine;
            this.operationStartColumn = operationStartColumn;
            this.operationStartOffset = operationStartOffset;
            this.operationEndLine = operationEndLine;
            this.operationEndColumn = operationEndColumn;
            this.operationEndOffset = operationEndOffset;
        }
    }

    private static final class LocatedDivisionFailure extends ArithmeticException {
        private final int site;

        private LocatedDivisionFailure(int site) {
            super("/ by zero");
            this.site = site;
        }

        @Override
        public Throwable fillInStackTrace() {
            // The site ID is sufficient; do not walk the failing stack.
            return this;
        }
    }

    private static final class TransportFailure extends RuntimeFailure {
        private final String operation;
        private final String category;
        private final String localEndpoint;
        private final String peerEndpoint;
        private final String listenerId;
        private final String streamId;
        private final String phase;
        private final Boolean inputCommitted;
        private final Boolean outputCommitted;
        private final Boolean ownershipCommitted;
        private final String platformCause;

        private TransportFailure(TransportFailure original) {
            super(original);
            this.operation = original.operation;
            this.category = original.category;
            this.localEndpoint = original.localEndpoint;
            this.peerEndpoint = original.peerEndpoint;
            this.listenerId = original.listenerId;
            this.streamId = original.streamId;
            this.phase = original.phase;
            this.inputCommitted = original.inputCommitted;
            this.outputCommitted = original.outputCommitted;
            this.ownershipCommitted = original.ownershipCommitted;
            this.platformCause = original.platformCause;
        }

        private TransportFailure(
            String operation,
            String category,
            String localEndpoint,
            String peerEndpoint,
            String listenerId,
            String streamId,
            String phase,
            Boolean inputCommitted,
            Boolean outputCommitted,
            Boolean ownershipCommitted,
            String platformCause,
            Throwable cause
        ) {
            super(
                transportFailureMessage(
                    operation,
                    category,
                    localEndpoint,
                    peerEndpoint,
                    listenerId,
                    streamId,
                    phase,
                    inputCommitted,
                    outputCommitted,
                    ownershipCommitted,
                    platformCause
                ),
                cause
            );
            this.operation = operation;
            this.category = category;
            this.localEndpoint = localEndpoint;
            this.peerEndpoint = peerEndpoint;
            this.listenerId = listenerId;
            this.streamId = streamId;
            this.phase = phase;
            this.inputCommitted = inputCommitted;
            this.outputCommitted = outputCommitted;
            this.ownershipCommitted = ownershipCommitted;
            this.platformCause = platformCause;
        }

        private void record() {
            recordTransportFailure(
                operation, category, localEndpoint, peerEndpoint, listenerId, streamId,
                phase, inputCommitted, outputCommitted, ownershipCommitted, platformCause
            );
        }
    }

    private static final class DiagnosticResultValue {
        final Object value;
        final FixtureHexDiagnostic fixtureHexDiagnostic;
        final ByteDiagnostic byteDiagnostic;
        final ValueDiagnostic valueDiagnostic;
        final ProtocolDiagnostic protocolDiagnostic;
        final TransportFailure transportFailure;

        DiagnosticResultValue(
            Object value,
            FixtureHexDiagnostic fixtureHexDiagnostic,
            ByteDiagnostic byteDiagnostic,
            ValueDiagnostic valueDiagnostic,
            ProtocolDiagnostic protocolDiagnostic
        ) {
            this(
                value,
                fixtureHexDiagnostic,
                byteDiagnostic,
                valueDiagnostic,
                protocolDiagnostic,
                null
            );
        }

        DiagnosticResultValue(
            Object value,
            FixtureHexDiagnostic fixtureHexDiagnostic,
            ByteDiagnostic byteDiagnostic,
            ValueDiagnostic valueDiagnostic,
            ProtocolDiagnostic protocolDiagnostic,
            TransportFailure transportFailure
        ) {
            this(
                value,
                fixtureHexDiagnostic,
                byteDiagnostic,
                valueDiagnostic,
                protocolDiagnostic,
                transportFailure,
                false
            );
        }

        DiagnosticResultValue(
            Object value,
            FixtureHexDiagnostic fixtureHexDiagnostic,
            ByteDiagnostic byteDiagnostic,
            ValueDiagnostic valueDiagnostic,
            ProtocolDiagnostic protocolDiagnostic,
            TransportFailure transportFailure,
            boolean valueIsFrozen
        ) {
            this.value = valueIsFrozen ? value : freezeValue(value);
            this.fixtureHexDiagnostic = fixtureHexDiagnostic;
            this.byteDiagnostic = byteDiagnostic;
            this.valueDiagnostic = valueDiagnostic;
            this.protocolDiagnostic = protocolDiagnostic;
            this.transportFailure = transportFailure;
        }

        @Override
        public boolean equals(Object other) {
            return java.util.Objects.equals(value, diagnosticResultValue(other));
        }

        @Override
        public int hashCode() {
            return java.util.Objects.hashCode(value);
        }

        @Override
        public String toString() {
            return format(value);
        }
    }

    public interface Fn {
        Object call(Object... args);
    }

    public interface CallsiteFn {
        Object call(Object[] args, Object callsite);
    }

    private static final class BoundCallsiteFn implements Fn, CallsiteFn {
        private final Object function;
        private final Object callsite;

        BoundCallsiteFn(Object function, Object callsite) {
            this.function = function;
            this.callsite = callsite;
        }

        @Override
        public Object call(Object... args) {
            return callAt(function, args, callsite);
        }

        @Override
        public Object call(Object[] args, Object forwardedCallsite) {
            return callAt(function, args, forwardedCallsite);
        }
    }

    private static final InheritableThreadLocal<java.util.List<HandlerFrame>> HANDLERS =
        new InheritableThreadLocal<java.util.List<HandlerFrame>>() {
            @Override
            protected java.util.List<HandlerFrame> childValue(java.util.List<HandlerFrame> parent) {
                return new java.util.ArrayList<HandlerFrame>(parent);
            }
            @Override
            protected java.util.List<HandlerFrame> initialValue() {
                return new java.util.ArrayList<HandlerFrame>();
            }
        };
    private static final ThreadLocal<HandlerFrame> INVOKED_HANDLER =
        new ThreadLocal<HandlerFrame>();
    private static final ThreadLocal<IoOwner> IO_PROVIDER_INVOCATION_OWNER =
        new ThreadLocal<IoOwner>();
    private static final ThreadLocal<IoOwner> IO_PROVIDER_ADMISSION_OWNER =
        new ThreadLocal<IoOwner>();
    private static final ThreadLocal<IoResource> IO_PROVIDER_RELEASE_RESOURCE =
        new ThreadLocal<IoResource>();

    private static final class NetworkResourceIdentity {
        private final HandlerFrame owner;
        private final Object resource;
        private final int hash;

        private NetworkResourceIdentity(HandlerFrame owner, Object resource) {
            this.owner = owner;
            this.resource = resource;
            this.hash = System.identityHashCode(resource);
        }

        @Override
        public int hashCode() {
            return hash;
        }

        @Override
        public boolean equals(Object other) {
            owner.networkResourceReleaseWork += 1L;
            return other instanceof NetworkResourceIdentity
                && resource == ((NetworkResourceIdentity) other).resource;
        }
    }

    private static final class HandlerFrame {
        private final String effect;
        private final java.util.Map<String, Fn> providers;
        private final Object[] context;
        private volatile boolean networkSystemClosed;
        private int networkSystemProducers;
        private long networkResourceReleaseWork;
        private volatile boolean ioProviderScopeClosed;
        private IoOwner ioOwner;
        private final java.util.List<Object> ioProviderReleaseFailures =
            new java.util.ArrayList<Object>();
        private final java.util.Map<NetworkResourceIdentity, Object> networkResources =
            new java.util.LinkedHashMap<NetworkResourceIdentity, Object>();

        private HandlerFrame(String effect, java.util.Map<String, Fn> providers, Object[] context) {
            this.effect = effect;
            this.providers = providers;
            this.context = context;
        }
    }

    public static Object pushHandler(String effect, Object[] operations, Object[] providers, Object[] context) {
        java.util.Map<String, Fn> table = new java.util.HashMap<String, Fn>();
        for (int index = 0; index < operations.length; index += 1) {
            table.put((String) operations[index], (Fn) providers[index]);
        }
        HANDLERS.get().add(new HandlerFrame(effect, table, context));
        return UNIT;
    }

    public static Object popHandler() {
        java.util.List<HandlerFrame> stack = HANDLERS.get();
        HandlerFrame frame = stack.get(stack.size() - 1);
        TaskCancellationFailure cancellation = null;
        try {
            closeIoProviderScope(frame);
        } catch (TaskCancellationFailure cancelled) {
            cancellation = cancelled;
        } finally {
            stack.remove(stack.size() - 1);
        }
        cleanupNetworkSystem(frame);
        if (cancellation != null) throw cancellation;
        return UNIT;
    }

    private static HandlerFrame currentHandlerFrame() {
        HandlerFrame frame = INVOKED_HANDLER.get();
        if (frame == null) throw new IllegalStateException("network system intrinsic used outside a handler operation");
        return frame;
    }

    private static HandlerFrame findHandler(String effect) {
        java.util.List<HandlerFrame> stack = HANDLERS.get();
        for (int index = stack.size() - 1; index >= 0; index--) {
            if (stack.get(index).effect.equals(effect)) return stack.get(index);
        }
        return null;
    }

    private static Object invokeHandler(HandlerFrame frame, String operation, Object[] args) {
        return invokeHandler(frame, operation, args, false);
    }

    private static Object invokeHandler(HandlerFrame frame, String operation, Object[] args, boolean http2Close) {
        Fn provider = frame.providers.get(operation);
        if (provider == null) throw new IllegalStateException("missing effect operation " + operation);
        Object[] providerArgs = new Object[frame.context.length + args.length];
        System.arraycopy(frame.context, 0, providerArgs, 0, frame.context.length);
        System.arraycopy(args, 0, providerArgs, frame.context.length, args.length);
        HandlerFrame previous = INVOKED_HANDLER.get();
        INVOKED_HANDLER.set(frame);
        try {
            return http2Close ? callHttp2CloseProvider(provider, providerArgs) : provider.call(providerArgs);
        } finally {
            if (previous == null) INVOKED_HANDLER.remove();
            else INVOKED_HANDLER.set(previous);
        }
    }

    private enum EffectDispatch {
        ORDINARY, HTTP2_CLOSE, HTTP2_CLOSE_WITH_CANCELLATION
    }

    public static Object perform(String effect, String operation, Object[] args) {
        return perform(effect, operation, args, EffectDispatch.ORDINARY);
    }

    private static Object performHttp2Close(String operation, Object resource, boolean replayCancellation) {
        EffectDispatch dispatch = replayCancellation
            ? EffectDispatch.HTTP2_CLOSE_WITH_CANCELLATION : EffectDispatch.HTTP2_CLOSE;
        return perform("std::net::IO", operation, new Object[] { resource }, dispatch);
    }

    private static Object perform(String effect, String operation, Object[] args, EffectDispatch dispatch) {
        HandlerFrame frame = findHandler(effect);
        if (frame == null) throw new IllegalStateException("unhandled effect operation " + effect + "::" + operation);
        Object providerFailure = ioProviderLexicalDispatchFailure(effect, operation, args, frame);
        if (providerFailure != null) return providerFailure;
        Object ownershipFailure = netSystemDispatchOwnershipFailure(effect, operation, args, frame);
        if (ownershipFailure != null) return ownershipFailure;
        IoOwner admittedOwner = ioProviderLexicalAdmissionOwner(effect, operation, args, frame);
        IoOwner previous = IO_PROVIDER_ADMISSION_OWNER.get();
        if (admittedOwner == null) IO_PROVIDER_ADMISSION_OWNER.remove();
        else IO_PROVIDER_ADMISSION_OWNER.set(admittedOwner);
        try {
            if (dispatch != EffectDispatch.ORDINARY) {
                return invokeHttp2CloseHandler(frame, operation, args,
                    dispatch == EffectDispatch.HTTP2_CLOSE_WITH_CANCELLATION);
            }
            return invokeHandler(frame, operation, args);
        } finally {
            if (previous == null) IO_PROVIDER_ADMISSION_OWNER.remove();
            else IO_PROVIDER_ADMISSION_OWNER.set(previous);
        }
    }

    private static Object invokeHttp2CloseHandler(
        HandlerFrame frame, String operation, Object[] args, boolean replayCancellation
    ) {
        TaskCancellation cancellation = CURRENT_TASK_CANCELLATION.get();
        if (cancellation == null) return invokeHandler(frame, operation, args);
        Http2CloseDispatch previous = cancellation.http2CloseDispatch;
        cancellation.http2CloseDispatch = new Http2CloseDispatch(frame, args[0]);
        Thread current = Thread.currentThread();
        boolean addedInterrupt = replayCancellation && !current.isInterrupted();
        if (replayCancellation) {
            // Keep the task's original delivery consumed. The new provider
            // scope can observe it once, even via a JVM wait whose cancellation
            // check runs only after interruption. Forwarding shares this scope.
            cancellation.replayingHttp2CloseCancellation = true;
            if (addedInterrupt) current.interrupt();
        }
        try {
            return invokeHandler(frame, operation, args, true);
        } finally {
            if (replayCancellation) {
                if (addedInterrupt && cancellation.replayingHttp2CloseCancellation) Thread.interrupted();
                cancellation.replayingHttp2CloseCancellation = false;
            }
            cancellation.http2CloseDispatch = previous;
        }
    }

    public static Result ok(Object value) {
        return Result.ok(value);
    }

    private static Result okPreservingValue(Object value) {
        return new Result(true, value);
    }

    public static Result err(Object value) {
        return Result.err(value);
    }

    public static Option some(Object value) {
        return Option.some(value);
    }

    public static Option none() {
        return Option.none();
    }

    public static Object listNil() {
        return ListValue.nil();
    }

    public static Object listCons(Object head, Object tail) {
        return ListValue.cons(head, tail);
    }

    public static Object adt(String name, Object[] payloads) {
        Object[] frozen = new Object[payloads.length];
        for (int index = 0; index < payloads.length; index += 1) {
            frozen[index] = freezeValue(payloads[index]);
        }
        return new Adt(name, frozen);
    }

    private static Object http2DiagnosticDetail(String name, Object[] payloads) {
        return adt(
            "RuntimeDiagnosticDetail::Http2Diagnostic",
            new Object[] { adt(name, payloads) }
        );
    }

    private static Object http2HpackDiagnosticDetail(String name, Object[] payloads) {
        return adt(
            "RuntimeDiagnosticDetail::Http2HpackDiagnostic",
            new Object[] { adt(name, payloads) }
        );
    }
