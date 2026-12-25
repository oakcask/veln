import com.sun.jdi.Bootstrap;
import com.sun.jdi.BooleanValue;
import com.sun.jdi.Location;
import com.sun.jdi.LongValue;
import com.sun.jdi.Method;
import com.sun.jdi.ObjectReference;
import com.sun.jdi.ReferenceType;
import com.sun.jdi.ThreadReference;
import com.sun.jdi.Value;
import com.sun.jdi.VirtualMachine;
import com.sun.jdi.event.BreakpointEvent;
import com.sun.jdi.event.ClassPrepareEvent;
import com.sun.jdi.event.Event;
import com.sun.jdi.event.EventSet;
import com.sun.jdi.event.ExceptionEvent;
import com.sun.jdi.event.MethodExitEvent;
import com.sun.jdi.event.ThreadDeathEvent;
import com.sun.jdi.event.VMStartEvent;
import com.sun.jdi.request.BreakpointRequest;
import com.sun.jdi.request.EventRequest;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.concurrent.TimeUnit;

// Test-only scheduler for the CLI's otherwise unmodified JVM program.
public class JoinBoundaryLauncher {
    private static final String RUNTIME = "VelnRuntime";
    private static final String TASK_ARGUMENT = "(Ljava/lang/Object;)Ljava/lang/Object;";
    private static final String HTTP2_JOIN_ARGUMENTS = "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;";
    private static final String CLEANUP_ARGUMENTS = "(LVelnRuntime$RuntimeFailure;Ljava/lang/Object;Ljava/lang/Object;)LVelnRuntime$RuntimeFailure;";
    private static final long TIMEOUT_MILLIS = 12_000;

    public static void main(String[] args) throws Exception {
        require(args.length >= 6 && args[3].equals("-cp") && args[5].equals("VelnEntry"),
            "expected the CLI JVM launch arguments: -cp <class directory> VelnEntry");
        String variant = args[2];
        int exit = run(args[0], Arrays.asList(args).subList(3, args.length), variant);
        Files.createFile(Path.of(args[1]));
        System.exit(exit);
    }

    private static int run(String java, List<String> args, String variant) throws Exception {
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
            handshake(connector.accept(options), deadline, variant);
            require(debuggee.waitFor(remainingMillis(deadline, "debuggee exit"), TimeUnit.MILLISECONDS),
                "debuggee did not exit after the " + variant + " handshake");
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

    private static void handshake(VirtualMachine vm, long deadline, String variant) throws Exception {
        var requests = vm.eventRequestManager();
        var prepare = requests.createClassPrepareRequest();
        prepare.addClassFilter(RUNTIME);
        prepare.setSuspendPolicy(EventRequest.SUSPEND_EVENT_THREAD);
        prepare.enable();
        next(vm, deadline, VMStartEvent.class, "debuggee start").set().resume();
        var ready = next(vm, deadline, ClassPrepareEvent.class, "VelnRuntime class preparation");
        requests.deleteEventRequest(prepare);
        switch (variant) {
            case "cancel" -> cancelAtWorkerCleanup(vm, deadline, ready);
            case "cancel-waiter" -> cancelWaitingForWorker(vm, deadline, ready);
            case "cancel-during-close" -> cancelDuringStreamClose(vm, deadline, ready);
            case "observer" -> waitForFailedWorkerBeforeObserverJoin(vm, deadline, ready);
            default -> throw new IllegalArgumentException("unknown join boundary variant: " + variant);
        }
    }

    private static void cancelAtWorkerCleanup(
        VirtualMachine vm, long deadline, Hit<ClassPrepareEvent> ready
    ) throws Exception {
        var requests = vm.eventRequestManager();
        var runtime = ready.event().referenceType();
        Method cleanup = method(runtime, "closeHttp2AfterWorkerFailure", CLEANUP_ARGUMENTS);
        Method cancel = method(runtime, "taskCancel", TASK_ARGUMENT);
        var cleanupGate = breakpoint(cleanup.locationOfCodeIndex(0), null);
        var cancelGate = breakpoint(cancel.locationOfCodeIndex(0), null);
        ready.set().resume();

        var first = next(vm, deadline, BreakpointEvent.class, "worker cleanup or taskCancel entry");
        String waitingFor = first.event().request().equals(cleanupGate) ? "taskCancel entry" : "worker cleanup";
        var second = next(vm, deadline, BreakpointEvent.class, waitingFor);
        var cleanupHit = first.event().request().equals(cleanupGate) ? first : second;
        var cancelHit = first.event().request().equals(cancelGate) ? first : second;
        require(cleanupHit.event().request().equals(cleanupGate) && cancelHit.event().request().equals(cancelGate),
            "expected exactly one worker cleanup entry and one taskCancel entry");
        var parent = cancelHit.event().thread();
        var task = (ObjectReference) parent.frame(0).getArgumentValues().getFirst();
        var service = cleanupHit.event().thread();
        require(!parent.equals(service) && field(task, "thread").equals(service),
            "taskCancel must target the service stopped at the worker cleanup entry");
        var cancellation = (ObjectReference) field(task, "cancellation");
        require(!((BooleanValue) field(cancellation, "requested")).value(),
            "service cancellation was already requested before the gate");

        // Remove the gates before resuming: the parent's outer join must not stop here.
        requests.deleteEventRequests(List.of(cleanupGate, cancelGate));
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
                // Read the Java flag without invoking a method on the suspended
                // service. An invocation could consume the pending interrupt.
                require(interrupted(service), "post-selection cancellation did not interrupt the service");
                // Resume with cancellation pending before the first close dispatch.
                cleanupHit.set().resume();
                returned.set().resume();
                return;
            }
            returned.set().resume();
        }
    }

    private static void cancelDuringStreamClose(VirtualMachine vm, long deadline, Hit<ClassPrepareEvent> ready)
        throws Exception {
        var requests = vm.eventRequestManager();
        var runtime = ready.event().referenceType();
        var cancel = method(runtime, "taskCancel", TASK_ARGUMENT);
        var cleanup = method(runtime, "closeHttp2AfterWorkerFailure", CLEANUP_ARGUMENTS);
        var close = method(runtime, "netSystemCloseStream", TASK_ARGUMENT);
        var receive = method(runtime, "channelRecv", TASK_ARGUMENT);
        var cancelGate = breakpoint(cancel.locationOfCodeIndex(0), null);
        ready.set().resume();

        // The scoped fake signals the parent after recording stream close and
        // releasing the trace state. The parent never releases the close wait.
        var cancelling = next(vm, deadline, BreakpointEvent.class, "taskCancel after stream close began");
        require(cancelling.event().request().equals(cancelGate), "expected the parent's taskCancel call");
        var parent = cancelling.event().thread();
        var target = (ObjectReference) parent.frame(0).getArgumentValues().getFirst();
        var service = (ThreadReference) field(target, "thread");
        require(!parent.equals(service), "expected the parent to cancel the service");
        requests.deleteEventRequest(cancelGate);
        while (service.status() != ThreadReference.THREAD_STATUS_WAIT) {
            remainingMillis(deadline, "stream-close handler blocked in channel receive");
        }
        service.suspend();
        try {
            var frames = service.frames();
            require(service.status() == ThreadReference.THREAD_STATUS_WAIT
                    && frames.stream().anyMatch(frame -> frame.location().method().equals(cleanup))
                    && frames.stream().anyMatch(frame -> frame.location().method().equals(close)),
                "service must be waiting inside its selected stream close");
            var receiver = frames.stream().filter(frame -> frame.location().method().equals(receive))
                .findFirst().orElseThrow(() -> new IllegalStateException("stream close must wait in channelRecv"));
            var channel = (ObjectReference) field((ObjectReference) receiver.getArgumentValues().getFirst(), "channel");
            require(((LongValue) field(channel, "capacity")).value() == 0
                    && ((LongValue) field(channel, "waitingReceivers")).value() == 1
                    && !((BooleanValue) field(channel, "closed")).value()
                    && !((BooleanValue) field(channel, "hasRendezvousValue")).value(),
                "stream close must be actually waiting on the empty rendezvous channel");
            require(!((BooleanValue) field((ObjectReference) field(target, "cancellation"), "requested")).value(),
                "service was already cancelled while entering stream close");
        } finally {
            service.resume();
        }

        var throwsInRuntime = requests.createExceptionRequest(null, true, true);
        throwsInRuntime.addClassFilter(runtime);
        throwsInRuntime.addThreadFilter(service);
        throwsInRuntime.setSuspendPolicy(EventRequest.SUSPEND_EVENT_THREAD);
        throwsInRuntime.enable();
        cancelling.set().resume();
        var closeListener = method(runtime, "netSystemCloseListener", TASK_ARGUMENT);
        ObjectReference previousFailure = null;
        for (var expectedClose : List.of(close, closeListener)) {
            String waitingFor = "task cancellation in the " + expectedClose.name() + " wait";
            var thrown = next(vm, deadline, ExceptionEvent.class, waitingFor);
            // The net system facade can rethrow the stream-close cancellation
            // on its way out. Count only a new failure from the next wait.
            while (thrown.event().exception().equals(previousFailure)) {
                thrown.set().resume();
                thrown = next(vm, deadline, ExceptionEvent.class, waitingFor);
            }
            var frames = service.frames();
            require(thrown.event().exception().referenceType().name().equals("VelnRuntime$TaskCancellationFailure")
                    && frames.stream().anyMatch(frame -> frame.location().method().equals(receive))
                    && frames.stream().anyMatch(frame -> frame.location().method().equals(expectedClose)),
                "expected " + waitingFor);
            previousFailure = thrown.event().exception();
            if (expectedClose.equals(closeListener)) requests.deleteEventRequest(throwsInRuntime);
            thrown.set().resume();
        }
    }

    private static void cancelWaitingForWorker(VirtualMachine vm, long deadline, Hit<ClassPrepareEvent> ready)
        throws Exception {
        var requests = vm.eventRequestManager();
        var runtime = ready.event().referenceType();
        var adapter = method(runtime, "http2JoinWithNetworkCleanup", HTTP2_JOIN_ARGUMENTS);
        var cancel = method(runtime, "taskCancel", TASK_ARGUMENT);
        var adapterGate = breakpoint(adapter.locationOfCodeIndex(0), null);
        var cancelGate = breakpoint(cancel.locationOfCodeIndex(0), null);
        ready.set().resume();

        // The fixture's join observer signals the parent only after adapter entry.
        var entered = next(vm, deadline, BreakpointEvent.class, "HTTP/2 join adapter entry");
        require(entered.event().request().equals(adapterGate), "expected adapter entry before taskCancel");
        var service = entered.event().thread();
        var worker = (ObjectReference) service.frame(0).getArgumentValues().getFirst();
        var future = (ObjectReference) field(worker, "future");
        requests.deleteEventRequest(adapterGate);
        entered.set().resume();

        var cancelling = next(vm, deadline, BreakpointEvent.class, "taskCancel entry");
        require(cancelling.event().request().equals(cancelGate), "expected the parent's taskCancel call");
        var parent = cancelling.event().thread();
        var target = (ObjectReference) parent.frame(0).getArgumentValues().getFirst();
        require(!parent.equals(service) && field(target, "thread").equals(service) && !target.equals(worker),
            "taskCancel must target the waiting service, not the gated worker");
        requests.deleteEventRequest(cancelGate);

        // Hold the parent until FutureTask.get actually parks the service on
        // this worker. The worker's fake read cannot complete before teardown.
        var blocker = vm.classesByName("java.lang.Thread").getFirst().fieldByName("parkBlocker");
        require(blocker != null, "expected the JDK Thread.parkBlocker field for the join wait gate");
        while (service.status() != ThreadReference.THREAD_STATUS_WAIT || !future.equals(service.getValue(blocker))) {
            remainingMillis(deadline, "service parked on its worker future");
        }

        var throwsInRuntime = requests.createExceptionRequest(null, true, true);
        throwsInRuntime.addClassFilter(runtime);
        throwsInRuntime.addThreadFilter(service);
        throwsInRuntime.setSuspendPolicy(EventRequest.SUSPEND_EVENT_THREAD);
        throwsInRuntime.enable();
        cancelling.set().resume();
        var thrown = next(vm, deadline, ExceptionEvent.class, "service cancellation unwinding the join");
        require(thrown.event().exception().referenceType().name().equals("VelnRuntime$TaskCancellationFailure")
                && service.frames().stream().anyMatch(frame -> frame.location().method().equals(adapter)),
            "the wait must throw task cancellation from the adapter, not return a typed join error");
        var workerCancellation = (ObjectReference) field(worker, "cancellation");
        require(!((BooleanValue) field(workerCancellation, "requested")).value()
                && field(future, "state").equals(future.referenceType().getValue(
                    future.referenceType().fieldByName("NEW"))),
            "the worker must remain incomplete and uncancelled while the service unwinds");
        requests.deleteEventRequest(throwsInRuntime);
        thrown.set().resume();
    }

    private static boolean interrupted(ThreadReference thread) {
        var type = thread.virtualMachine().classesByName("java.lang.Thread").getFirst();
        var flag = type.fieldByName("interrupted");
        require(flag != null, "expected the JDK Thread.interrupted field for the join gate");
        return ((BooleanValue) thread.getValue(flag)).value();
    }

    private static void waitForFailedWorkerBeforeObserverJoin(
        VirtualMachine vm, long deadline, Hit<ClassPrepareEvent> ready
    ) throws Exception {
        var requests = vm.eventRequestManager();
        var runtime = ready.event().referenceType();
        var adapter = method(runtime, "http2JoinWithNetworkCleanup", HTTP2_JOIN_ARGUMENTS);
        var adapterGate = breakpoint(adapter.locationOfCodeIndex(0), null);
        ready.set().resume();

        var entered = next(vm, deadline, BreakpointEvent.class, "HTTP/2 join adapter entry");
        var service = entered.event().thread();
        var worker = (ObjectReference) service.frame(0).getArgumentValues().getFirst();
        var workerThread = (ThreadReference) field(worker, "thread");
        var death = requests.createThreadDeathRequest();
        death.addThreadFilter(workerThread);
        death.setSuspendPolicy(EventRequest.SUSPEND_NONE);
        death.enable();
        var join = method(runtime, "taskJoin", TASK_ARGUMENT);
        var observerGate = breakpoint(join.locationOfCodeIndex(0), service);
        requests.deleteEventRequest(adapterGate);
        entered.set().resume();

        boolean workerFinished = false;
        Hit<BreakpointEvent> observer = null;
        ObjectReference shared = null;
        while (!workerFinished || observer == null) {
            var hit = next(vm, deadline, Event.class, "observer's nested join and service worker exit");
            if (hit.event() instanceof ThreadDeathEvent died && died.request().equals(death)) {
                workerFinished = true;
                hit.set().resume();
            } else if (hit.event() instanceof BreakpointEvent stopped && stopped.request().equals(observerGate)) {
                var joined = (ObjectReference) service.frame(0).getArgumentValues().getFirst();
                if (joined.equals(worker)) {
                    // The previous adapter implementation called public taskJoin(worker) first.
                    hit.set().resume();
                } else {
                    require(service.frames().stream().anyMatch(frame ->
                            frame.location().declaringType().equals(runtime)
                                && frame.location().method().name().equals("invokeHandler")),
                        "the nested shared join must originate in the service's waiting observer");
                    shared = joined;
                    observer = new Hit<>(stopped, hit.set());
                }
            } else {
                throw new IllegalStateException("unexpected event while gating the waiting observer: " + hit.event());
            }
        }
        requests.deleteEventRequests(List.of(observerGate, death));

        // Thread exit is after FutureTask publishes its result. Read both completed
        // futures to prove that the old identity test will misclassify the observer.
        var workerFailure = failedOutcome(worker, service);
        var sharedFailure = failedOutcome(shared, service);
        require(workerFailure.equals(sharedFailure),
            "the HTTP/2 worker and observer's shared task must carry the identical failure");
        observer.set().resume();
    }

    private static ObjectReference failedOutcome(ObjectReference task, ThreadReference observer) throws Exception {
        var future = (ObjectReference) field(task, "future");
        var exceptionNow = method(future.referenceType(), "exceptionNow", "()Ljava/lang/Throwable;");
        return (ObjectReference) future.invokeMethod(observer, exceptionNow, List.of(),
            ObjectReference.INVOKE_SINGLE_THREADED);
    }

    private static Method method(ReferenceType owner, String name, String signature) {
        var methods = owner.methodsByName(name, signature);
        require(methods.size() == 1,
            "expected " + owner.name() + "." + name + signature + "; update the join boundary breakpoint");
        return methods.getFirst();
    }

    private static BreakpointRequest breakpoint(Location location, ThreadReference thread) {
        var request = location.virtualMachine().eventRequestManager().createBreakpointRequest(location);
        if (thread != null) request.addThreadFilter(thread);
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
        require(set != null, "timed out waiting for " + stage + "; check the fixture and JDI gates");
        require(set.size() == 1 && type.isInstance(set.iterator().next()),
            "expected " + stage + " during the join boundary handshake, got " + set);
        return new Hit<>(type.cast(set.iterator().next()), set);
    }

    private static long remainingMillis(long deadline, String stage) {
        long remaining = deadline - System.nanoTime();
        require(remaining > 0, "timed out waiting for " + stage + "; check the fixture and JDI gates");
        // An event-queue timeout of zero would wait forever.
        return Math.max(1, TimeUnit.NANOSECONDS.toMillis(remaining));
    }

    private static void require(boolean condition, String message) {
        if (!condition) throw new IllegalStateException(message);
    }
}
