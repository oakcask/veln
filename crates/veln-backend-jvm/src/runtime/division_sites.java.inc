    // Called only at the reporting boundary, after user frames and defers unwind.
    private static LocatedOperatorFailure divisionLocation(String programClass, int site) {
        // Matches the reserved resource suffix in classfile/division_sites.rs.
        try (var stream = VelnRuntime.class.getResourceAsStream("/" + programClass + "$D.class")) {
            if (stream != null) {
                var metadata = java.lang.classfile.ClassFile.of().parse(stream.readAllBytes());
                for (var attribute : metadata.attributes()) {
                    if (attribute instanceof java.lang.classfile.attribute.UnknownAttribute sites
                        && sites.attributeName().equalsString("VelnDivisionSites")) {
                        return readDivisionLocation(java.nio.ByteBuffer.wrap(sites.contents()), site);
                    }
                }
            }
        } catch (java.io.IOException ignored) {
            // Missing source information must not replace the arithmetic failure.
        }
        return null;
    }

    // Matches the payload written by classfile/division_sites.rs.
    private static LocatedOperatorFailure readDivisionLocation(java.nio.ByteBuffer data, int site) {
        var files = new String[data.getInt()];
        for (int i = 0; i < files.length; i++) {
            var text = new byte[data.getInt()];
            data.get(text);
            files[i] = new String(text, java.nio.charset.StandardCharsets.UTF_8);
        }
        int siteBytes = 10 * Integer.BYTES;
        if (site < 0 || site >= data.remaining() / siteBytes) {
            return null;
        }
        data.position(data.position() + site * siteBytes);
        String file = files[data.getInt()];
        int divisorLine = data.getInt(), divisorColumn = data.getInt(), divisorOffset = data.getInt();
        int endLine = data.getInt(), endColumn = data.getInt(), endOffset = data.getInt();
        return new LocatedOperatorFailure(
            "runtime.division_by_zero", "division divisor is zero", "/", 0L, file,
            divisorLine, divisorColumn, divisorOffset,
            endLine, endColumn, endOffset,
            data.getInt(), data.getInt(), data.getInt(),
            endLine, endColumn, endOffset
        );
    }
