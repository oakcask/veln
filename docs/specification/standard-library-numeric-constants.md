---
role: specification
authority: normative
specification-coverage: usage=#usage; behavior=#behavior; limits=#limits
update-when: The exported std numeric constant names, types, values, non-finite semantics, or compiler-owned materialization boundary changes.
---

# Standard-library Numeric Constants

The exported `std::num::int` and `std::num::float` modules provide named scalar
boundaries. Reading a constant is pure and performs no host effect.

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

The checked
[`numeric-constants`](../../examples/specification/run/numeric-constants/)
example covers source imports, exact integer endpoints, finite boundary
relationships, and non-finite comparisons. The standard-library
[`Int`](../../crates/veln-stdlib/veln/num/int.test.veln) and
[`Float`](../../crates/veln-stdlib/veln/num/float.test.veln) companions cover
forwarding the values through local bindings and records. The checked
[`numeric-constants-invalid`](../../examples/specification/check/numeric-constants-invalid/)
example covers call and type errors.

## Limits

The modules provide constants only. They do not define approximate comparison,
classification, parsing, formatting, or arithmetic helpers. NaN payload and
sign are intentionally not part of the public contract.
