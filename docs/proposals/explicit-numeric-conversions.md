---
role: proposal
update-when: The proposed Int and Float conversion names, module ownership, rounding, checked truncation, or verification boundaries change.
---

# Explicit Int and Float Conversions

Add two pure functions to the existing [standard numeric modules](../specification/standard-library-numeric-constants.md). This is a proposal only; neither function is currently available.

## Motivation and scope

Ordinary assignment does not convert an `Int` to a `Float`. Once
[arithmetic and ordering](../specification/types.md#operators-and-diagnostics)
require matching operand types, an operation such as `count * rate` cannot
combine an integer count with a fractional rate without an explicit
conversion. An annotated `Float` result must not silently turn integer
arithmetic into float arithmetic. Callers should choose both which values to
convert and whether to convert before or after an operation.

The existing `std::num::int` and `std::num::float` modules own the operations by
destination type. Each conversion constructs a value of the destination type
from the named source type, following `D::from_S`. This puts construction
under the module for the value callers want to obtain. There are no prelude
aliases, new syntax, implicit coercions, string-based conversions, or
collection overloads. Calls use ordinary function syntax and formatting. The
proposed usage is:

```veln
use num::int from "std"
use num::float from "std"

pub fn average(total: Int, count: Int) -> Float
	float::from_int(total) / float::from_int(count)
end

pub fn whole_units(value: Float) -> Option<Int>
	int::from_float(value)
end
```

## Contract

| Export | Ordinary callable type |
| --- | --- |
| `std::num::float::from_int` | `fn(Int) -> Float` |
| `std::num::int::from_float` | `fn(Float) -> Option<Int>` |

- `float::from_int` rounds the exact signed 64-bit integer to the nearest
  binary64 value, breaking ties toward the value with an even significand.
  The result is always finite. Zero becomes positive zero. Integers not
  exactly representable in binary64 may lose precision. In particular, the
  maximum `Int` rounds to `2^63`, which is outside the `Int` range.
- `int::from_float` returns `Some` of the mathematical integer obtained
  by truncating a finite input toward zero if that integer is in
  `[-2^63, 2^63 - 1]`. Both signs of zero produce `Some(0)`. An out-of-range
  result, either infinity, or any NaN returns `None`. It neither saturates nor
  wraps. `None` deliberately combines cases for which there is no usable
  integer; callers need no choice among recovery operations from this API.

Neither conversion performs effects, changes state, or fails abruptly for
any value of its input type. The two operations are not guaranteed inverses.
A backend can supply private primitives, but must not expose a second public
entry point or vary the behavior by backend.

## Related work and alternatives

Source-owned `S::to_D` names would organize conversion around the input.
Destination-owned `D::from_S` names instead organize it as construction of
the requested value, so this proposal uses `float::from_int` and
`int::from_float` as the sole public paths. The `from_float` name identifies
the source type; its contract specifies checked truncation toward zero, not
exact conversion or rounding to nearest. There is no source-owned alias.

The [Java Language Specification, Java SE 25, §5.1.2](https://docs.oracle.com/javase/specs/jls/se25/html/jls-5.html#jls-5.1.2)
rounds `long` to `double` to nearest even and explicitly allows loss of
precision. The proposal adopts that value rule, not Java's implicit widening:
Veln keeps assignment and operators free of implicit scalar conversion. The
[Rust Reference's float-to-integer cast](https://doc.rust-lang.org/reference/expressions/operator-expr.html#r-expr.as.numeric.float-as-int)
truncates toward zero but saturates overflow and maps NaN to zero. The proposal
adopts the truncation rule but returns `None` instead of making invalid input
indistinguishable from an ordinary integer. Rejecting fractional inputs would
serve exact conversion, not the explicit whole-unit operation proposed here.

## Planned acceptance and completion

| Case | Required observation | Verification |
| --- | --- | --- |
| Integer division and converted division | `7 / 2` is `3`; `float::from_int(7) / float::from_int(2)` is `3.5`; converting the quotient gives `3.0`. | Numeric module companions |
| Mixed-source computation | An integer count converted before multiplication by a float rate, e.g. `float::from_int(3) * 0.25`, yields `0.75`; the count stays `Int`. | Float companion |
| Exactness and ties | `0` becomes positive zero; `2^53 + 1` rounds to `2^53`, and `2^53 + 3` to `2^53 + 4`, with symmetric results for negative inputs. | Float companion, using fixed independent values |
| Integer endpoints | `int::min` maps to `-0x1p63`; `int::max` maps to `0x1p63`. | Float companion |
| Fractional and zero inputs | `3.9` and `-3.9` give `Some(3)` and `Some(-3)`; both zero signs and both signs of the smallest subnormal give `Some(0)`. | Int companion |
| Range edges | `-0x1p63` gives `Some(int::min)`; the largest binary64 below `0x1p63` gives `Some(9223372036854774784)`; `0x1p63` and the next binary64 below `-0x1p63` give `None`. | Int companion |
| Non-finite inputs | Both infinities and NaN give `None`. | Int companion |
| Signatures and admission | Imported calls and monomorphic function values have the declared pure types. Reversed operand types and using the checked result as a bare `Int` are rejected. | Accepted and rejected typing fixtures for ordinary call and assignment judgments; source-level export and checker coverage |

Use the [ordinary call and assignment rules](../specification/typing/README.md)
with these monomorphic signatures. Add distinguishing accepted and rejected
fixtures without introducing an implicit-conversion rule; check the generated
rule diff at completion. Keep scalar runtime results in the Veln [stdlib
companions](../reference/toolchain-test-harness.md#test-placement-policy).
Verify import and public signature publication independently of companion
execution, and verify any private backend bridge at its own boundary.
Export coverage must accept `float::from_int` and `int::from_float` and reject the source-owned
`int::to_float` and `float::trunc_to_int` paths.

On completion, publish the signatures and conversion rules in the current
numeric module specification, link the checked evidence, and remove this
proposal and its catalog entry.
