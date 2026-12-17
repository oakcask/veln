---
role: specification
authority: normative
specification-coverage: usage=#usage; behavior=#behavior; limits=#limits
update-when: The exported std::num::int or std::num::float names, constant values, conversion signatures or outcomes, or compiler-private boundaries change.
---

# Standard-library Numeric Constants and Conversions

The exported `std::num::int` and `std::num::float` modules provide named scalar
boundaries and explicit conversions between `Int` and `Float`. Reading a
constant or calling a conversion is pure and performs no host effect.

## Usage

Import either module explicitly:

```veln
use num::int from "std"
use num::float from "std"
```

The integer module exports these immutable `Int` values:

| Name | Value |
| --- | --- |
| `int::min` | `-9223372036854775808` |
| `int::max` | `9223372036854775807` |

The Float module exports these immutable binary64 values. The bit encodings are
written as unsigned hexadecimal words for specification purposes; Veln does not
expose them as integer literals through this API.

| Name | Meaning | Required value or encoding |
| --- | --- | --- |
| `float::min` | Most negative finite value | −(2 − 2^-52) × 2^1023; bits `ffefffffffffffff` |
| `float::max` | Largest finite value | (2 − 2^-52) × 2^1023; bits `7fefffffffffffff` |
| `float::min_positive_normal` | Smallest positive normal value | 2^-1022; bits `0010000000000000` |
| `float::min_positive` | Smallest positive nonzero value | 2^-1074; bits `0000000000000001` |
| `float::epsilon` | Gap from 1 to the next greater value | 2^-52; bits `3cb0000000000000` |
| `float::infinity` | Positive infinity | Bits `7ff0000000000000` |
| `float::neg_infinity` | Negative infinity | Bits `fff0000000000000` |
| `float::nan` | A quiet NaN | All exponent bits and the quiet bit are set; sign and remaining payload are unspecified |

These names are module immutable values, not functions. Calling one reports
the ordinary not-callable diagnostic. Its declared scalar type participates in
ordinary type checking.

Each conversion belongs to the module of its destination type:

| Name | Signature |
| --- | --- |
| `float::from_int` | `fn(Int) -> Float` |
| `int::from_float` | `fn(Float) -> Option<Int>` |

Convert operands before an operation to use floating-point arithmetic. For
example, `7 / 2` produces the `Int` `3`, while
`float::from_int(7) / float::from_int(2)` produces the `Float` `3.5`.
Converting the integer quotient afterward produces `3.0`. Match the result of
`int::from_float` to use the integer in `Some` or handle `None`: for example,
`int::from_float(-3.9)` returns `Some(-3)`, but
`int::from_float(float::infinity)` returns `None`.

## Behavior

`float::min` and `float::max` are finite bounds; they are distinct from the two
infinities. `float::min_positive_normal` excludes subnormal values, while
`float::min_positive` includes them. `float::epsilon` is not a universal
absolute comparison tolerance and is not the smallest positive value.

`float::nan` is a quiet NaN. Its sign and payload are unspecified. It follows
the scalar Float comparison rules: it is unequal to itself and every other
Float. The infinity constants follow the same arithmetic and comparison rules
as other binary64 infinities.

The finite Float constants use exact hexadecimal source literals. The
non-finite values and the otherwise unspellable minimum `Int` are materialized
through compiler-owned private declarations in the embedded standard package.
The compiler recognizes their trusted build metadata together with their exact
reserved identity. User and dependency source cannot create that metadata by
copying the declaration text.

`float::from_int` rounds the exact signed 64-bit input to the nearest
binary64 value. At a midpoint it selects the value with an even significand.
The result is always finite, and integer zero becomes positive zero.

`int::from_float` truncates a finite input toward zero. It returns `Some` of
the truncated integer if it is in `[-2^63, 2^63 - 1]`. Both signs of zero
produce `Some(0)`. An out-of-range result, either infinity, or any NaN
produces `None`. The conversion never saturates, wraps, or fails abruptly.

## Limits

The conversions are not guaranteed inverses. `float::from_int` can lose
precision; in particular, converting `int::max` gives `2^63`, which
`int::from_float` rejects. NaN payload and sign are not part of this API's
contract.

The conversions have no aliases in the prelude or in the source type's module.
They use ordinary calls and function values and do not add implicit
conversions to ordinary assignments or
[operators](types.md#operators-and-diagnostics). Their behavior does not depend
on the backend, and the implementation primitives are
[private compiler adapters](source-less-lookup.md#lookup-consumers).
The modules do not define approximate comparison, classification, parsing,
formatting, or arithmetic helpers.

## Verification

The [`Int`](../../crates/veln-stdlib/veln/num/int.test.veln) and
[`Float`](../../crates/veln-stdlib/veln/num/float.test.veln) companions check
numeric outcomes. The [`numeric-conversions`](../../examples/specification/check/numeric-conversions/case.toml)
and [`numeric-conversions-rejected`](../../examples/specification/check/numeric-conversions-rejected/case.toml)
cases check import, ordinary function typing, and name visibility. The
[`numeric-conversion-signatures`](../../examples/specification/mcp/numeric-conversion-signatures/case.toml)
MCP case checks the signature labels shown to an importing consumer. The
[ordinary typing judgments](typing/README.md) also check the resolved
[accepted calls and references](typing/typing-fixtures/expressions/accepted/numeric-conversions.pl),
[rejected expressions](typing/typing-fixtures/expressions/rejected/numeric-conversions.pl),
and the assignments that [preserve `Option<Int>`](typing/typing-fixtures/assignable/accepted/numeric-conversions.pl)
or [reject a bare `Int`](typing/typing-fixtures/assignable/rejected/numeric-conversions.pl).

The [`numeric-constants`](../../examples/specification/run/numeric-constants/case.toml)
and [`numeric-constants-invalid`](../../examples/specification/check/numeric-constants-invalid/case.toml)
cases check the constant source and runtime contracts.
