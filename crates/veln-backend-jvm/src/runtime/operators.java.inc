    public static Object numericIntToFloat(Object value) {
        return Double.valueOf((double) asLong(value));
    }

    public static Object numericFloatToInt(Object value) {
        double input = asDouble(value);
        // The upper bound is exclusive. No binary64 value lies between the
        // lower bound and the next smaller integer. NaN fails this test too.
        if (input >= -0x1p63 && input < 0x1p63) {
            return some(Long.valueOf((long) input));
        }
        return none();
    }

    public static Object floatNegate(Object value) {
        return Double.valueOf(-asDouble(value));
    }

    public static Object floatAdd(Object left, Object right) {
        return Double.valueOf(asDouble(left) + asDouble(right));
    }

    public static Object floatSubtract(Object left, Object right) {
        return Double.valueOf(asDouble(left) - asDouble(right));
    }

    public static Object floatMultiply(Object left, Object right) {
        return Double.valueOf(asDouble(left) * asDouble(right));
    }

    public static Object floatDivide(Object left, Object right) {
        return Double.valueOf(asDouble(left) / asDouble(right));
    }

    public static Object floatLess(Object left, Object right) {
        return Boolean.valueOf(asDouble(left) < asDouble(right));
    }

    public static Object floatLessEqual(Object left, Object right) {
        return Boolean.valueOf(asDouble(left) <= asDouble(right));
    }

    public static Object floatGreater(Object left, Object right) {
        return Boolean.valueOf(asDouble(left) > asDouble(right));
    }

    public static Object floatGreaterEqual(Object left, Object right) {
        return Boolean.valueOf(asDouble(left) >= asDouble(right));
    }
    public static Object not(Object value) {
        return Boolean.valueOf(!asBool(value));
    }

    public static Object bitwiseNot(Object value) {
        return Long.valueOf(~asLong(value));
    }

    public static Object negate(Object value) {
        if (isFloating(value)) {
            return floatNegate(value);
        }
        return Long.valueOf(-asLong(value));
    }

    public static Object add(Object left, Object right) {
        if (isFloating(left) || isFloating(right)) {
            return floatAdd(left, right);
        }
        return Long.valueOf(asLong(left) + asLong(right));
    }

    public static Object subtract(Object left, Object right) {
        if (isFloating(left) || isFloating(right)) {
            return floatSubtract(left, right);
        }
        return Long.valueOf(asLong(left) - asLong(right));
    }

    public static Object multiply(Object left, Object right) {
        if (isFloating(left) || isFloating(right)) {
            return floatMultiply(left, right);
        }
        return Long.valueOf(asLong(left) * asLong(right));
    }

    public static Object divide(Object left, Object right) {
        if (isFloating(left) || isFloating(right)) {
            return floatDivide(left, right);
        }
        return Long.valueOf(asLong(left) / asLong(right));
    }

    public static Object divideLocated(
        Object left,
        Object right,
        String sourceFile,
        int divisorStartLine,
        int divisorStartColumn,
        int divisorStartOffset,
        int divisorEndLine,
        int divisorEndColumn,
        int divisorEndOffset,
        int operationStartLine,
        int operationStartColumn,
        int operationStartOffset,
        int operationEndLine,
        int operationEndColumn,
        int operationEndOffset
    ) {
        long divisor = asLong(right);
        if (divisor == 0L) {
            throw new LocatedDivisionFailure(
                "runtime.division_by_zero",
                "division divisor is zero",
                "/",
                divisor,
                sourceFile,
                divisorStartLine,
                divisorStartColumn,
                divisorStartOffset,
                divisorEndLine,
                divisorEndColumn,
                divisorEndOffset,
                operationStartLine,
                operationStartColumn,
                operationStartOffset,
                operationEndLine,
                operationEndColumn,
                operationEndOffset
            );
        }
        return Long.valueOf(asLong(left) / divisor);
    }

    public static Object remainder(
        Object left,
        Object right,
        String sourceFile,
        int divisorStartLine,
        int divisorStartColumn,
        int divisorStartOffset,
        int divisorEndLine,
        int divisorEndColumn,
        int divisorEndOffset,
        int operationStartLine,
        int operationStartColumn,
        int operationStartOffset,
        int operationEndLine,
        int operationEndColumn,
        int operationEndOffset
    ) {
        long divisor = asLong(right);
        if (divisor == 0L) {
            throw new LocatedOperatorFailure(
                "runtime.remainder_by_zero",
                "remainder divisor is zero",
                "%",
                divisor,
                sourceFile,
                divisorStartLine,
                divisorStartColumn,
                divisorStartOffset,
                divisorEndLine,
                divisorEndColumn,
                divisorEndOffset,
                operationStartLine,
                operationStartColumn,
                operationStartOffset,
                operationEndLine,
                operationEndColumn,
                operationEndOffset
            );
        }
        return Long.valueOf(asLong(left) % divisor);
    }

    public static Object equal(Object left, Object right) {
        return Boolean.valueOf(valueEqual(left, right));
    }

    public static Object notEqual(Object left, Object right) {
        return Boolean.valueOf(!valueEqual(left, right));
    }

    // Do not short-circuit on shared object identity: a payload may be NaN.
    private static boolean valueEqual(Object left, Object right) {
        left = diagnosticResultValue(left);
        right = diagnosticResultValue(right);
        while (left instanceof ListValue && right instanceof ListValue) {
            ListValue a = (ListValue) left;
            ListValue b = (ListValue) right;
            if (a.cons != b.cons) return false;
            if (!a.cons) return true;
            if (!valueEqual(a.head, b.head)) return false;
            left = diagnosticResultValue(a.tail);
            right = diagnosticResultValue(b.tail);
        }
        if (isFloating(left) && isFloating(right)) {
            return asDouble(left) == asDouble(right);
        }
        if (left instanceof Option && right instanceof Option) {
            Option a = (Option) left;
            Option b = (Option) right;
            return a.some == b.some && (!a.some || valueEqual(a.value, b.value));
        }
        if (left instanceof Result && right instanceof Result) {
            Result a = (Result) left;
            Result b = (Result) right;
            return a.ok == b.ok && valueEqual(a.value, b.value);
        }
        if (left instanceof Adt && right instanceof Adt) {
            Adt a = (Adt) left;
            Adt b = (Adt) right;
            if (!a.name.equals(b.name) || a.payloads.length != b.payloads.length) return false;
            for (int index = 0; index < a.payloads.length; index += 1) {
                if (!valueEqual(a.payloads[index], b.payloads[index])) return false;
            }
            return true;
        }
        if (left instanceof FrozenByteChunk && right instanceof FrozenByteChunk) {
            return valueEqual(((FrozenByteChunk) left).bytes(), ((FrozenByteChunk) right).bytes());
        }
        if (left instanceof FrozenByteView && right instanceof FrozenByteView) {
            FrozenByteView a = (FrozenByteView) left;
            FrozenByteView b = (FrozenByteView) right;
            return a.logicalOffset == b.logicalOffset && a.count == b.count
                && valueEqual(a.chunk, b.chunk);
        }
        if (left instanceof java.util.List<?> && right instanceof java.util.List<?>) {
            java.util.List<?> a = (java.util.List<?>) left;
            java.util.List<?> b = (java.util.List<?>) right;
            if (a.size() != b.size()) return false;
            java.util.Iterator<?> other = b.iterator();
            for (Object element : a) {
                if (!valueEqual(element, other.next())) return false;
            }
            return true;
        }
        if (left instanceof java.util.Map<?, ?> && right instanceof java.util.Map<?, ?>) {
            return equalEntries((java.util.Map<?, ?>) left, (java.util.Map<?, ?>) right);
        }
        return java.util.Objects.equals(left, right);
    }

    private static boolean equalEntries(java.util.Map<?, ?> left, java.util.Map<?, ?> right) {
        if (left.size() != right.size()) return false;
        // Record labels and ordinary scalar keys agree with Java lookup.
        boolean lookup = true;
        for (Object key : left.keySet()) {
            lookup &= key instanceof String || key instanceof Long || key instanceof Boolean
                || key instanceof Unit || key instanceof PathValue;
        }
        if (lookup) {
            for (java.util.Map.Entry<?, ?> entry : left.entrySet()) {
                if (!right.containsKey(entry.getKey())
                    || !valueEqual(entry.getValue(), right.get(entry.getKey()))) return false;
            }
            return true;
        }
        // Structural keys can disagree with Java lookup (especially signed
        // zero). Pair entries one-to-one, without depending on iteration order.
        java.util.ArrayList<java.util.Map.Entry<?, ?>> unmatched =
            new java.util.ArrayList<java.util.Map.Entry<?, ?>>(right.entrySet());
        for (java.util.Map.Entry<?, ?> entry : left.entrySet()) {
            int index = 0;
            while (index < unmatched.size()) {
                java.util.Map.Entry<?, ?> candidate = unmatched.get(index);
                if (valueEqual(entry.getKey(), candidate.getKey())
                    && valueEqual(entry.getValue(), candidate.getValue())) break;
                index += 1;
            }
            if (index == unmatched.size()) return false;
            unmatched.set(index, unmatched.get(unmatched.size() - 1));
            unmatched.remove(unmatched.size() - 1);
        }
        return true;
    }

    public static Object less(Object left, Object right) {
        if (isFloating(left) || isFloating(right)) {
            return floatLess(left, right);
        }
        return Boolean.valueOf(asLong(left) < asLong(right));
    }

    public static Object lessEqual(Object left, Object right) {
        if (isFloating(left) || isFloating(right)) {
            return floatLessEqual(left, right);
        }
        return Boolean.valueOf(asLong(left) <= asLong(right));
    }

    public static Object greater(Object left, Object right) {
        if (isFloating(left) || isFloating(right)) {
            return floatGreater(left, right);
        }
        return Boolean.valueOf(asLong(left) > asLong(right));
    }

    public static Object greaterEqual(Object left, Object right) {
        if (isFloating(left) || isFloating(right)) {
            return floatGreaterEqual(left, right);
        }
        return Boolean.valueOf(asLong(left) >= asLong(right));
    }

    public static Object and(Object left, Object right) {
        return Boolean.valueOf(asBool(left) && asBool(right));
    }

    public static Object or(Object left, Object right) {
        return Boolean.valueOf(asBool(left) || asBool(right));
    }

    public static Object bitwiseAnd(Object left, Object right) {
        return Long.valueOf(asLong(left) & asLong(right));
    }

    public static Object bitwiseOr(Object left, Object right) {
        return Long.valueOf(asLong(left) | asLong(right));
    }

    public static Object bitwiseXor(Object left, Object right) {
        return Long.valueOf(asLong(left) ^ asLong(right));
    }

    private static int checkedShiftCount(Object value, String operator) {
        long count = asLong(value);
        if (count < 0 || count > 63) {
            throw new RuntimeFailure(
                "invalid shift count " + count + " for operator `" + operator
                    + "`; expected a value between 0 and 63"
            );
        }
        return (int) count;
    }

    private static int checkedShiftCountLocated(
        Object value,
        String operator,
        String sourceFile,
        int countStartLine,
        int countStartColumn,
        int countStartOffset,
        int countEndLine,
        int countEndColumn,
        int countEndOffset,
        int operationStartLine,
        int operationStartColumn,
        int operationStartOffset,
        int operationEndLine,
        int operationEndColumn,
        int operationEndOffset
    ) {
        long count = asLong(value);
        if (count < 0 || count > 63) {
            throw new LocatedOperatorFailure(
                "runtime.invalid_shift_count",
                "invalid shift count " + count + " for operator `" + operator
                    + "`; expected a value between 0 and 63",
                operator,
                count,
                sourceFile,
                countStartLine,
                countStartColumn,
                countStartOffset,
                countEndLine,
                countEndColumn,
                countEndOffset,
                operationStartLine,
                operationStartColumn,
                operationStartOffset,
                operationEndLine,
                operationEndColumn,
                operationEndOffset
            );
        }
        return (int) count;
    }

    public static Object shiftLeft(Object left, Object right) {
        return Long.valueOf(asLong(left) << checkedShiftCount(right, "<<"));
    }

    public static Object shiftLeftLocated(
        Object left,
        Object right,
        String sourceFile,
        int countStartLine, int countStartColumn, int countStartOffset,
        int countEndLine, int countEndColumn, int countEndOffset,
        int operationStartLine, int operationStartColumn, int operationStartOffset,
        int operationEndLine, int operationEndColumn, int operationEndOffset
    ) {
        int count = checkedShiftCountLocated(
            right, "<<", sourceFile,
            countStartLine, countStartColumn, countStartOffset,
            countEndLine, countEndColumn, countEndOffset,
            operationStartLine, operationStartColumn, operationStartOffset,
            operationEndLine, operationEndColumn, operationEndOffset
        );
        return Long.valueOf(asLong(left) << count);
    }

    public static Object shiftRight(Object left, Object right) {
        return Long.valueOf(asLong(left) >> checkedShiftCount(right, ">>"));
    }

    public static Object shiftRightLocated(
        Object left,
        Object right,
        String sourceFile,
        int countStartLine, int countStartColumn, int countStartOffset,
        int countEndLine, int countEndColumn, int countEndOffset,
        int operationStartLine, int operationStartColumn, int operationStartOffset,
        int operationEndLine, int operationEndColumn, int operationEndOffset
    ) {
        int count = checkedShiftCountLocated(
            right, ">>", sourceFile,
            countStartLine, countStartColumn, countStartOffset,
            countEndLine, countEndColumn, countEndOffset,
            operationStartLine, operationStartColumn, operationStartOffset,
            operationEndLine, operationEndColumn, operationEndOffset
        );
        return Long.valueOf(asLong(left) >> count);
    }

    public static Object shiftRightLogical(Object left, Object right) {
        return Long.valueOf(asLong(left) >>> checkedShiftCount(right, ">>>"));
    }

    public static Object shiftRightLogicalLocated(
        Object left,
        Object right,
        String sourceFile,
        int countStartLine, int countStartColumn, int countStartOffset,
        int countEndLine, int countEndColumn, int countEndOffset,
        int operationStartLine, int operationStartColumn, int operationStartOffset,
        int operationEndLine, int operationEndColumn, int operationEndOffset
    ) {
        int count = checkedShiftCountLocated(
            right, ">>>", sourceFile,
            countStartLine, countStartColumn, countStartOffset,
            countEndLine, countEndColumn, countEndOffset,
            operationStartLine, operationStartColumn, operationStartOffset,
            operationEndLine, operationEndColumn, operationEndOffset
        );
        return Long.valueOf(asLong(left) >>> count);
    }

    public static Object pipe(Object left, Object right) {
        return right;
    }
