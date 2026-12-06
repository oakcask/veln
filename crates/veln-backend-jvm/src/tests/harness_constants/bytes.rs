pub(in super::super) const RUNTIME_BYTE_HEX_HARNESS: &str = r#"
public final class RuntimeByteHexHarness {
    public static void main(String[] args) {
        System.out.println(VelnRuntime.byteChunkFromHex("0001ff"));
        System.out.println(VelnRuntime.byteChunkFromHex("00 01\nff\t10"));
        System.out.println(VelnRuntime.byteChunkFromHex("0x00"));
        System.out.println(VelnRuntime.byteChunkFromHex("00_1"));
        System.out.println(VelnRuntime.byteChunkFromHex("0 0"));
        System.out.println(VelnRuntime.byteChunkFromHex("00#comment"));
        System.out.println(VelnRuntime.byteChunkFromHex("00:01"));
        System.out.println(VelnRuntime.byteChunkFromHex("001"));
    }
}
"#;

pub(in super::super) const RUNTIME_BYTE_VIEW_HARNESS: &str = r#"
public final class RuntimeByteViewHarness {
    public static void main(String[] args) {
        Object chunk = ((VelnRuntime.Result) VelnRuntime.byteChunkFromHex("00010203ff")).value();
        Object view = ((VelnRuntime.Result) VelnRuntime.byteView(
            chunk,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(1))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(3))).value()
        )).value();
        Object wideView = ((VelnRuntime.Result) VelnRuntime.byteView(
            chunk,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(1))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(4))).value()
        )).value();
        Object two = ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(2))).value();
        Object viewPrefix = ((VelnRuntime.Result) VelnRuntime.byteViewTake(view, two)).value();
        Object viewSuffix = ((VelnRuntime.Result) VelnRuntime.byteViewDrop(view, two)).value();
        Object viewSlice = ((VelnRuntime.Result) VelnRuntime.byteViewSlice(
            wideView,
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(1))).value(),
            two
        )).value();
        Object outputChunks = VelnRuntime.byteChunksAppend(
            VelnRuntime.byteChunksOne(VelnRuntime.byteViewToChunk(viewPrefix)),
            VelnRuntime.byteChunksOne(VelnRuntime.byteViewToChunk(viewSuffix))
        );
        System.out.println(VelnRuntime.byteReadU8Be(view));
        System.out.println(VelnRuntime.byteReadU16Be(view));
        System.out.println(VelnRuntime.byteReadU24Be(view));
        System.out.println(VelnRuntime.byteReadU16Le(view));
        System.out.println(VelnRuntime.byteReadU24Le(view));
        System.out.println(VelnRuntime.byteViewCount(view));
        System.out.println(VelnRuntime.byteReadU16Be(viewPrefix));
        System.out.println(VelnRuntime.byteReadU8Be(viewSuffix));
        System.out.println(VelnRuntime.byteReadU16Be(viewSlice));
        System.out.println(outputChunks);
        System.out.println(VelnRuntime.byteViewDrop(view, ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(4))).value()));
        System.out.println(VelnRuntime.byteReadU31Be(wideView));
        Object maxU31 = ((VelnRuntime.Result) VelnRuntime.byteWriteU31Be(Long.valueOf(2147483647))).value();
        Object maxU31View = ((VelnRuntime.Result) VelnRuntime.byteView(
            maxU31,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(4))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU31Be(maxU31View));
        Object maxU32 = ((VelnRuntime.Result) VelnRuntime.byteWriteU32Be(Long.valueOf(4294967295L))).value();
        Object maxU32View = ((VelnRuntime.Result) VelnRuntime.byteView(
            maxU32,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(4))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU32Be(maxU32View));
        Object maxU40 = ((VelnRuntime.Result) VelnRuntime.byteWriteU40Be(Long.valueOf(1099511627775L))).value();
        Object maxU40View = ((VelnRuntime.Result) VelnRuntime.byteView(
            maxU40,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(5))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU40Be(maxU40View));
        Object maxU48 = ((VelnRuntime.Result) VelnRuntime.byteWriteU48Be(Long.valueOf(281474976710655L))).value();
        Object maxU48View = ((VelnRuntime.Result) VelnRuntime.byteView(
            maxU48,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(6))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU48Be(maxU48View));
        Object maxU31Le = ((VelnRuntime.Result) VelnRuntime.byteWriteU31Le(Long.valueOf(2147483647))).value();
        Object maxU31LeView = ((VelnRuntime.Result) VelnRuntime.byteView(
            maxU31Le,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(4))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU31Le(maxU31LeView));
        Object maxU32Le = ((VelnRuntime.Result) VelnRuntime.byteWriteU32Le(Long.valueOf(4294967295L))).value();
        Object maxU32LeView = ((VelnRuntime.Result) VelnRuntime.byteView(
            maxU32Le,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(4))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU32Le(maxU32LeView));
        Object maxU40Le = ((VelnRuntime.Result) VelnRuntime.byteWriteU40Le(Long.valueOf(1099511627775L))).value();
        Object maxU40LeView = ((VelnRuntime.Result) VelnRuntime.byteView(
            maxU40Le,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(5))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU40Le(maxU40LeView));
        Object maxU48Le = ((VelnRuntime.Result) VelnRuntime.byteWriteU48Le(Long.valueOf(281474976710655L))).value();
        Object maxU48LeView = ((VelnRuntime.Result) VelnRuntime.byteView(
            maxU48Le,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(6))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU48Le(maxU48LeView));
        Object maxU64 = ((VelnRuntime.Result) VelnRuntime.byteWriteU64Be(Long.MAX_VALUE)).value();
        Object maxU64View = ((VelnRuntime.Result) VelnRuntime.byteView(
            maxU64,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(8))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU64Be(maxU64View));
        Object maxU64Le = ((VelnRuntime.Result) VelnRuntime.byteWriteU64Le(Long.MAX_VALUE)).value();
        Object maxU64LeView = ((VelnRuntime.Result) VelnRuntime.byteView(
            maxU64Le,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(8))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU64Le(maxU64LeView));
        System.out.println(VelnRuntime.byteWriteU16Le(Long.valueOf(4660)));
        System.out.println(VelnRuntime.byteWriteU24Le(Long.valueOf(66051)));
        System.out.println(VelnRuntime.byteWriteU32Le(Long.valueOf(16909060)));
        System.out.println(VelnRuntime.byteReadU24Be(((VelnRuntime.Result) VelnRuntime.byteView(
            chunk,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(2))).value()
        )).value()));
        System.out.println(VelnRuntime.byteReadU24Le(((VelnRuntime.Result) VelnRuntime.byteView(
            chunk,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(2))).value()
        )).value()));
        System.out.println(VelnRuntime.byteView(
            chunk,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(4))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(2))).value()
        ));
        System.out.println(VelnRuntime.byteWriteU8Be(Long.valueOf(256)));
        System.out.println(VelnRuntime.byteWriteU32Le(Long.valueOf(4294967296L)));
        System.out.println(VelnRuntime.byteReadU31Be(maxU32View));
        System.out.println(VelnRuntime.byteReadU31Le(maxU32LeView));
        Object overflowU64View = ((VelnRuntime.Result) VelnRuntime.byteView(
            ((VelnRuntime.Result) VelnRuntime.byteChunkFromHex("ffffffffffffffff")).value(),
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(8))).value()
        )).value();
        System.out.println(VelnRuntime.byteReadU64Be(overflowU64View));
        System.out.println(VelnRuntime.byteReadU64Le(overflowU64View));
        Object frame = ((VelnRuntime.Result) VelnRuntime.byteChunkFromHex("000005010400000001")).value();
        Object frameView = ((VelnRuntime.Result) VelnRuntime.byteView(
            frame,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(9))).value()
        )).value();
        System.out.println(VelnRuntime.byteDecodeHttp2FrameHeader(frameView));
        Object widthFixture = ((VelnRuntime.Result) VelnRuntime.byteChunkFromHex("1234deadbeef")).value();
        Object widthFixtureView = ((VelnRuntime.Result) VelnRuntime.byteView(
            widthFixture,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(6))).value()
        )).value();
        System.out.println(VelnProgram.fn_decode_width_fixture(widthFixtureView));
        Object validationFixture = ((VelnRuntime.Result) VelnRuntime.byteChunkFromHex("00000504")).value();
        Object validationFixtureView = ((VelnRuntime.Result) VelnRuntime.byteView(
            validationFixture,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(4))).value()
        )).value();
        System.out.println(VelnProgram.fn_decode_validation_fixture(validationFixtureView));
        Object invalidValidationFixture = ((VelnRuntime.Result) VelnRuntime.byteChunkFromHex("00000506")).value();
        Object invalidValidationFixtureView = ((VelnRuntime.Result) VelnRuntime.byteView(
            invalidValidationFixture,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(4))).value()
        )).value();
        System.out.println(VelnProgram.fn_decode_validation_fixture(invalidValidationFixtureView));
        Object reservedFrame = ((VelnRuntime.Result) VelnRuntime.byteChunkFromHex("000005010480000001")).value();
        Object reservedView = ((VelnRuntime.Result) VelnRuntime.byteView(
            reservedFrame,
            ((VelnRuntime.Result) VelnRuntime.byteOffset(Long.valueOf(0))).value(),
            ((VelnRuntime.Result) VelnRuntime.byteCount(Long.valueOf(9))).value()
        )).value();
        System.out.println(VelnRuntime.byteDecodeHttp2FrameHeader(reservedView));
    }
}
"#;
