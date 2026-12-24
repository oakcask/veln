import com.sun.jdi.Bootstrap;
import com.sun.jdi.BooleanValue;
import com.sun.jdi.Location;
import com.sun.jdi.Method;
import com.sun.jdi.ObjectReference;
import com.sun.jdi.Value;
import com.sun.jdi.VirtualMachine;
import com.sun.jdi.event.BreakpointEvent;
import com.sun.jdi.event.ClassPrepareEvent;
import com.sun.jdi.event.Event;
import com.sun.jdi.event.EventSet;
import com.sun.jdi.event.MethodExitEvent;
import com.sun.jdi.event.VMStartEvent;
import com.sun.jdi.request.BreakpointRequest;
import com.sun.jdi.request.EventRequest;
import java.lang.classfile.ClassFile;
import java.lang.classfile.Instruction;
import java.lang.classfile.Opcode;
import java.lang.classfile.attribute.CodeAttribute;
import java.lang.classfile.instruction.TypeCheckInstruction;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.concurrent.TimeUnit;

// Test-only: stop the service at taskJoin's RuntimeFailure athrow, not in its wait.
public class JoinCancellationLauncher {
    private static final String RUNTIME = "VelnRuntime";
    private static final String TASK_ARGUMENT = "(Ljava/lang/Object;)Ljava/lang/Object;";
    private static final long TIMEOUT_MILLIS = 12_000;

    public static void main(String[] args) throws Exception {
        require(args.length >= 5 && args[2].equals("-cp") && args[4].equals("VelnEntry"),
            "expected the CLI JVM launch arguments: -cp <class directory> VelnEntry");
        var code = (CodeAttribute) ClassFile.of().parse(Path.of(args[3], RUNTIME + ".class"))
            .methods().stream()
            .filter(method -> method.methodName().equalsString("taskJoin")
                && method.methodType().equalsString(TASK_ARGUMENT))
            .findFirst().orElseThrow().code().orElseThrow();
        int rethrow = runtimeFailureRethrow(code);
        int exit = run(args[0], Arrays.asList(args).subList(2, args.length), code, rethrow);
        Files.createFile(Path.of(args[1]));
        System.exit(exit);
    }

    private static int runtimeFailureRethrow(CodeAttribute code) {
        int found = -1;
        int offset = 0;
        boolean afterRuntimeFailureCast = false;
        for (var element : code) {
            if (!(element instanceof Instruction instruction)) continue;
            if (afterRuntimeFailureCast && instruction.opcode() == Opcode.ATHROW) {
                require(found < 0, "multiple RuntimeFailure throws in taskJoin; identify the worker rethrow");
                found = offset;
            }
            afterRuntimeFailureCast = instruction instanceof TypeCheckInstruction check
                && check.opcode() == Opcode.CHECKCAST
                && check.type().asInternalName().equals(RUNTIME + "$RuntimeFailure");
            offset += instruction.sizeInBytes();
        }
        require(found >= 0, "no RuntimeFailure checkcast/athrow in taskJoin; update the rethrow gate");
        return found;
    }

    private static int run(String java, List<String> args, CodeAttribute code, int rethrow) throws Exception {
        var connector = Bootstrap.virtualMachineManager().listeningConnectors().stream()
            .filter(candidate -> candidate.name().equals("com.sun.jdi.SocketListen"))
            .findFirst().orElseThrow();
        var options = connector.defaultArguments();
        options.get("localAddress").setValue("127.0.0.1");
        options.get("timeout").setValue(Long.toString(TIMEOUT_MILLIS));
        String address = connector.startListening(options);
        Process debuggee = null;
        long deadline = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(TIMEOUT_MILLIS);
        try {
            // The debugger listens on loopback; server=n keeps JDWP banners out of stdout.
            var command = new ArrayList<>(List.of(java,
                "-agentlib:jdwp=transport=dt_socket,server=n,suspend=y,address=" + address));
            command.addAll(args);
            debuggee = new ProcessBuilder(command).inheritIO().start();
            handshake(connector.accept(options), deadline, code, rethrow);
            require(debuggee.waitFor(remainingMillis(deadline, "debuggee exit"), TimeUnit.MILLISECONDS),
                "debuggee did not exit after the cancellation handshake");
            return debuggee.exitValue();
        } finally {
            try {
                if (debuggee != null && debuggee.isAlive()) {
                    debuggee.destroyForcibly();
                    require(debuggee.waitFor(2, TimeUnit.SECONDS), "could not reap the debuggee");
                }
            } finally {
                connector.stopListening(options);
            }
        }
    }

    private static void handshake(VirtualMachine vm, long deadline, CodeAttribute code, int rethrow)
        throws Exception {
        var requests = vm.eventRequestManager();
        var prepare = requests.createClassPrepareRequest();
        prepare.addClassFilter(RUNTIME);
        prepare.setSuspendPolicy(EventRequest.SUSPEND_EVENT_THREAD);
        prepare.enable();
        next(vm, deadline, VMStartEvent.class, "debuggee start").set().resume();
        var ready = next(vm, deadline, ClassPrepareEvent.class, "VelnRuntime class preparation");
        requests.deleteEventRequest(prepare);
        var runtime = ready.event().referenceType();
        Method join = runtime.methodsByName("taskJoin", TASK_ARGUMENT).getFirst();
        Method cancel = runtime.methodsByName("taskCancel", TASK_ARGUMENT).getFirst();
        require(Arrays.equals(code.codeArray(), join.bytecodes()),
            "loaded taskJoin differs from the class file used to locate the rethrow");
        var joinGate = breakpoint(join.locationOfCodeIndex(rethrow));
        var cancelGate = breakpoint(cancel.locationOfCodeIndex(0));
        ready.set().resume();

        var first = next(vm, deadline, BreakpointEvent.class, "taskJoin rethrow or taskCancel entry");
        String waitingFor = first.event().request().equals(joinGate) ? "taskCancel entry" : "taskJoin rethrow";
        var second = next(vm, deadline, BreakpointEvent.class, waitingFor);
        var joinHit = first.event().request().equals(joinGate) ? first : second;
        var cancelHit = first.event().request().equals(cancelGate) ? first : second;
        require(joinHit.event().request().equals(joinGate) && cancelHit.event().request().equals(cancelGate),
            "expected exactly one taskJoin rethrow and one taskCancel entry");
        var parent = cancelHit.event().thread();
        var task = (ObjectReference) parent.frame(0).getArgumentValues().getFirst();
        var service = joinHit.event().thread();
        require(!parent.equals(service) && field(task, "thread").equals(service),
            "taskCancel must target the service stopped at taskJoin's RuntimeFailure rethrow");
        var cancellation = (ObjectReference) field(task, "cancellation");
        require(!((BooleanValue) field(cancellation, "requested")).value(),
            "service cancellation was already requested before the gate");

        // Remove the gates before resuming: the parent's outer join must not stop here.
        requests.deleteEventRequests(List.of(joinGate, cancelGate));
        var exit = requests.createMethodExitRequest();
        exit.addClassFilter(runtime);
        exit.addThreadFilter(parent);
        exit.setSuspendPolicy(EventRequest.SUSPEND_EVENT_THREAD);
        exit.enable();
        cancelHit.set().resume();
        while (true) {
            var returned = next(vm, deadline, MethodExitEvent.class, "taskCancel return");
            if (returned.event().method().equals(cancel)) {
                require(((BooleanValue) field(cancellation, "requested")).value(),
                    "taskCancel returned without requesting cancellation of the suspended service");
                requests.deleteEventRequest(exit);
                joinHit.set().resume();
                returned.set().resume();
                return;
            }
            returned.set().resume();
        }
    }

    private static BreakpointRequest breakpoint(Location location) {
        var request = location.virtualMachine().eventRequestManager().createBreakpointRequest(location);
        request.setSuspendPolicy(EventRequest.SUSPEND_EVENT_THREAD);
        request.enable();
        return request;
    }

    private static Value field(ObjectReference object, String name) {
        return object.getValue(object.referenceType().fieldByName(name));
    }

    private record Hit<E extends Event>(E event, EventSet set) {}

    private static <E extends Event> Hit<E> next(VirtualMachine vm, long deadline, Class<E> type, String stage)
        throws InterruptedException {
        EventSet set = vm.eventQueue().remove(remainingMillis(deadline, stage));
        require(set != null, "timed out waiting for " + stage + "; check the cancellation fixture and JDI gates");
        require(set.size() == 1 && type.isInstance(set.iterator().next()),
            "expected " + stage + " during cancellation handshake, got " + set);
        return new Hit<>(type.cast(set.iterator().next()), set);
    }

    private static long remainingMillis(long deadline, String stage) {
        long remaining = deadline - System.nanoTime();
        require(remaining > 0, "timed out waiting for " + stage + "; check the cancellation fixture and JDI gates");
        // An event-queue timeout of zero would wait forever.
        return Math.max(1, TimeUnit.NANOSECONDS.toMillis(remaining));
    }

    private static void require(boolean condition, String message) {
        if (!condition) throw new IllegalStateException(message);
    }
}
