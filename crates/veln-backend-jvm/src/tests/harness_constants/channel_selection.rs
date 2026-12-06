pub(in super::super) const RUNTIME_CHANNEL_SELECT_MANY_TIMEOUT_RESULT_HARNESS: &str = r#"
public final class RuntimeChannelSelectManyTimeoutResultHarness {
    public static void main(String[] args) {
        Object first = VelnRuntime.channelBounded(Long.valueOf(1));
        Object second = VelnRuntime.channelBounded(Long.valueOf(1));
        Object third = VelnRuntime.channelBounded(Long.valueOf(1));
        VelnRuntime.channelSend(VelnRuntime.recordField(second, "tx"), Long.valueOf(21));
        VelnRuntime.channelSend(VelnRuntime.recordField(third, "tx"), Long.valueOf(34));
        Object readyReceivers = VelnRuntime.listCons(
            VelnRuntime.recordField(first, "rx"),
            VelnRuntime.listCons(
                VelnRuntime.recordField(second, "rx"),
                VelnRuntime.listCons(VelnRuntime.recordField(third, "rx"), VelnRuntime.listNil())
            )
        );
        System.out.println(VelnRuntime.channelSelectManyTimeoutResult(readyReceivers, Long.valueOf(10)));

        Object timeoutFirst = VelnRuntime.channelBounded(Long.valueOf(1));
        Object timeoutSecond = VelnRuntime.channelBounded(Long.valueOf(1));
        Object timeoutReceivers = VelnRuntime.listCons(
            VelnRuntime.recordField(timeoutFirst, "rx"),
            VelnRuntime.listCons(VelnRuntime.recordField(timeoutSecond, "rx"), VelnRuntime.listNil())
        );
        System.out.println(VelnRuntime.channelSelectManyTimeoutResult(timeoutReceivers, Long.valueOf(0)));

        Object interruptFirst = VelnRuntime.channelBounded(Long.valueOf(1));
        Object interruptSecond = VelnRuntime.channelBounded(Long.valueOf(1));
        Object interruptReceivers = VelnRuntime.listCons(
            VelnRuntime.recordField(interruptFirst, "rx"),
            VelnRuntime.listCons(VelnRuntime.recordField(interruptSecond, "rx"), VelnRuntime.listNil())
        );
        Thread.currentThread().interrupt();
        System.out.println(VelnRuntime.channelSelectManyTimeoutResult(interruptReceivers, Long.valueOf(10000)));
        Thread.interrupted();

        Object cancelledTokenOwner = VelnRuntime.timeCancelOwner();

        Object cancelledToken = VelnRuntime.timeCancelTokenFrom(cancelledTokenOwner);
        VelnRuntime.timeCancel(cancelledTokenOwner);
        Object cancelledReceivers = VelnRuntime.listCons(
            VelnRuntime.recordField(VelnRuntime.channelBounded(Long.valueOf(1)), "rx"),
            VelnRuntime.listCons(
                VelnRuntime.recordField(VelnRuntime.channelBounded(Long.valueOf(1)), "rx"),
                VelnRuntime.listNil()
            )
        );
        System.out.println(VelnRuntime.channelSelectManyTimeoutCancellable(
            cancelledReceivers,
            Long.valueOf(10000),
            cancelledToken
        ));

        final Object waitTokenOwner = VelnRuntime.timeCancelOwner();

        final Object waitToken = VelnRuntime.timeCancelTokenFrom(waitTokenOwner);
        Thread canceller = new Thread(new Runnable() {
            public void run() {
                try {
                    Thread.sleep(10L);
                } catch (InterruptedException error) {
                    Thread.currentThread().interrupt();
                }
                VelnRuntime.timeCancel(waitTokenOwner);
            }
        });
        Object waitingReceivers = VelnRuntime.listCons(
            VelnRuntime.recordField(VelnRuntime.channelBounded(Long.valueOf(1)), "rx"),
            VelnRuntime.listCons(
                VelnRuntime.recordField(VelnRuntime.channelBounded(Long.valueOf(1)), "rx"),
                VelnRuntime.listNil()
            )
        );
        canceller.start();
        System.out.println(VelnRuntime.channelSelectManyTimeoutCancellable(
            waitingReceivers,
            Long.valueOf(10000),
            waitToken
        ));
    }
}
"#;
