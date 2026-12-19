    private record DivisionMethod(String name, String descriptor) {}

    private record DivisionLocations(
        String[] files,
        java.util.Map<DivisionMethod, java.nio.ByteBuffer> methods
    ) {
        private static final StackWalker WALKER =
            StackWalker.getInstance(StackWalker.Option.RETAIN_CLASS_REFERENCE);
        private static final int SITE_BYTES = 11 * Integer.BYTES;
        private static final DivisionLocations EMPTY = new DivisionLocations(new String[0], java.util.Map.of());
        private static final ClassValue<DivisionLocations> BY_CLASS = new ClassValue<>() {
            @Override
            protected DivisionLocations computeValue(Class<?> owner) {
                String resource = "/" + owner.getName().replace('.', '/') + "$DivisionSites.class";
                try (var stream = owner.getResourceAsStream(resource)) {
                    if (stream != null) {
                        var metadata = java.lang.classfile.ClassFile.of().parse(stream.readAllBytes());
                        for (var attribute : metadata.attributes()) {
                            if (attribute instanceof java.lang.classfile.attribute.UnknownAttribute sites
                                && sites.attributeName().equalsString("VelnDivisionSites")) {
                                return read(java.nio.ByteBuffer.wrap(sites.contents()));
                            }
                        }
                    }
                } catch (java.io.IOException ignored) {
                    // Source metadata is optional; the arithmetic failure still occurs.
                }
                return EMPTY;
            }
        };

        // Matches the payload written by classfile/division_sites.rs.
        private static DivisionLocations read(java.nio.ByteBuffer data) {
            var files = new String[data.getInt()];
            for (int i = 0; i < files.length; i++) {
                files[i] = readText(data);
            }
            var methods = new java.util.HashMap<DivisionMethod, java.nio.ByteBuffer>();
            while (data.hasRemaining()) {
                var method = new DivisionMethod(readText(data), readText(data));
                int size = data.getInt() * SITE_BYTES;
                methods.put(method, data.slice(data.position(), size));
                data.position(data.position() + size);
            }
            return new DivisionLocations(files, methods);
        }

        private static String readText(java.nio.ByteBuffer data) {
            var text = new byte[data.getInt()];
            data.get(text);
            return new String(text, java.nio.charset.StandardCharsets.UTF_8);
        }

        private LocatedDivisionFailure failureAt(StackWalker.StackFrame frame) {
            var sites = methods.get(new DivisionMethod(frame.getMethodName(), frame.getDescriptor()));
            if (sites == null) {
                return null;
            }
            int bci = frame.getByteCodeIndex();
            int low = 0;
            int high = sites.limit() / SITE_BYTES;
            while (low < high) {
                int mid = (low + high) >>> 1;
                int offset = mid * SITE_BYTES;
                int siteBci = sites.getInt(offset);
                if (siteBci < bci) {
                    low = mid + 1;
                } else if (siteBci > bci) {
                    high = mid;
                } else {
                    var site = sites.slice(offset, SITE_BYTES);
                    site.getInt(); // BCI
                    return new LocatedDivisionFailure(
                        files[site.getInt()],
                        site.getInt(), site.getInt(), site.getInt(), // divisor start
                        site.getInt(), site.getInt(), site.getInt(), // divisor end
                        site.getInt(), site.getInt(), site.getInt()  // operation start
                    );
                }
            }
            return null;
        }
    }
