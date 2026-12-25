---
role: specification
authority: normative
update-when: The compiler-provided source-less lookup descriptors, registry failure details, or publication boundary change.
specification-coverage: usage=#lookup-consumers; behavior=#source-less-lookup-registry; limits=#limits
---

# Source-Less Lookup

This page specifies compiler-provided symbols that can participate in source lookup but do not originate from source declarations.

## Source-Less Lookup Registry

Every compiler-provided symbol that participates in source lookup has an
explicit source-less name class. Runtime, prelude, compiler-adapter, implicit
standard-name module, built-in type-syntax, and built-in ADT descriptors
validate their module segments, spelling, declared name class, and lookup key
before lookup state is published.

Each source-less descriptor module segment and descriptor leaf name must be
consumable by the source parser for the concrete lookup route that the
descriptor publishes. The first byte must satisfy the declared name class:
module and function segments start with an ASCII lowercase letter, and type
and constructor segments start with an ASCII uppercase letter. Remaining bytes
must be ASCII letters, ASCII digits, or `_`, and the complete segment must not
be a source keyword. A descriptor leaf containing `::`, `-`, or any other byte
that source lookup cannot produce as part of one identifier segment is an
invalid source lookup key. A bare prelude lookup key whose one-segment
spelling is parsed as a literal instead of a name path is also an invalid
source lookup key. The contextual boolean literal spellings `true` and
`false` therefore cannot publish bare prelude lookup routes, while the same
leaf spellings can publish qualified lookup routes that the parser represents
as name paths, such as `module::true`. Because `handles` is an ordinary
identifier rather than a source keyword, a function-class source-less
descriptor can publish it as one lookup segment.

Registry construction is atomic. Valid input publishes one complete immutable
source-less lookup registry set. If any provider descriptor is invalid, the
shared publication result fails with span-less
`toolchain.invalid_symbol_case`, and no lookup state from the other source-less
providers is published.

The failure details contain `provider`, `name`, `name_class`, and
`required_initial`. The diagnostic kind is `toolchain`; source-less descriptor
failures do not produce source `name.invalid_case` diagnostics. Invalid source
lookup keys, duplicate lookup keys, and descriptor class mismatches use the
same id and detail fields. Invalid lookup-key messages state that the source
lookup key is invalid. Duplicate lookup-key messages state that the lookup key
is duplicated.

Source-less providers expose these lookup keys. Runtime descriptor modules are
single source lookup segments; a runtime descriptor whose module string would
produce a three-or-more-segment key fails publication as an invalid lookup key.
Prelude, compiler-adapter, built-in type-syntax, built-in ADT type, and
built-in ADT constructor leaves must each be one source lookup identifier
segment. The prelude-builtin module key is validated even when there are no
compiler adapter descriptors to publish.

| Provider detail | Lookup key |
| --- | --- |
| Runtime descriptors | `module::name` |
| Prelude descriptors | the exact source prelude helper name |
| Compiler-adapter descriptors reporting `compiler_adapter` | `prelude_builtin::name` |
| The implicit standard module name reporting `standard_names` | `prelude` |
| Built-in type-syntax descriptors reporting `type_syntax` | the built-in type constructor spelling |
| Built-in ADT descriptors reporting `adt` | type and constructor lookup keys, such as `Option` and `Option::Some`; opaque network and filesystem IO resource types publish only their type names |

## Lookup Consumers

Normal lookup consumers use the published source-less registry state. Qualified
`prelude::name` helper lookup compares the qualifier against the published
standard module key before selecting a prelude descriptor or classifying a
prelude effect helper. Qualified `prelude_builtin::name` helper lookup
compares the qualifier against the published prelude-builtin module key before
selecting a compiler-adapter descriptor. Public type-annotation reference
helpers and internal type annotation parsing check built-in type constructor
arity through the published built-in type-syntax registry. Built-in ADT lookup
seeds application registry state from the published built-in ADT registry.
Published built-in ADT descriptors also classify variant-refinement
availability. Finite descriptors expose their constructor set to refinement
analysis. The finite `Option`, `Result`, and `List` descriptors carry explicit
compiler-owned nominal identities. A public alias that terminates at one of
those descriptors retains that identity and its constructor set. Alias lookup
also provides an opaque descriptor for the compiler-owned `Dict` identity. A
`Dict` alias therefore retains dictionary identity without acquiring
constructors or variant refinements.

Compiler-known time calls publish qualified runtime lookup keys rather than
source declarations. The cancellation surface is the owner/token API specified
by the [time boundary](effects.md#network-and-time-boundary-calls). Removed
cancellation names have no source-less lookup routes or compatibility targets;
calling them reports `name.unresolved`. The checked
`examples/specification/check/cancellation-legacy-api-removed/` example
corroborates this lookup boundary.

Opaque descriptors expose only their type identity. The opaque `NetListener`,
`NetStream`, `IoOwner`, `IoResource`, `FsFilesystem`, `FsMutableFilesystem`,
`IoReader`, `IoWriter`, `IoSeeker`, `IoReaderAt`, `IoWriterAt`, `IoCloser`,
`IoSyncer`, and `FsTruncater` entries therefore let exported standard-package
type aliases resolve to their compiler-provided resource identities without
making a resource source-constructible or refinable. A built-in type-syntax identity
without an ADT descriptor likewise exposes no finite variant set. A source or
imported type with the same displayed name retains its source-owned nominal
identity; source-less fallback does not grant it a compiler-owned identity.
The resulting annotation and assignment behavior is specified by
[Types](types.md#compatibility-and-limits) and
[Diagnostic JSON](diagnostics-json.md#diagnostic-families).
When a qualified variant-refinement base identifies a source declaration, that
source identity takes precedence over a same-spelled built-in type-syntax or
ADT descriptor. Source-less lookup supplies a fallback; it does not replace or
make ambiguous an exact qualified source identity.

Finite source-less ADT descriptors support ordinary variant-refinement
analysis, but they do not become source ADTs for format-neutral schema field
eligibility. A schema field that refines a source-less ADT therefore publishes
no generated format-neutral encode helper and reports
`schema.format_neutral_encode_helper`. The
[source-surface field rules](source-surface.md#format-neutral-fields) own the
eligible schema shapes.

Private compiler adapters, including the `net_system_*` operations used by
`std::net::system()`, the `production_metric_index_*` operations used by
`std::observe::production`, and the `observation_*` operations used by the
synchronous and buffered exporters in `std::observe`, publish only their
qualified `prelude_builtin::name` keys. The filesystem provider adapters,
including `io_provider_state` and `io_provider_state_update`, and the
`string_contains_nul` and `string_nul` adapters used by the portable path
module and its companion tests use the same qualified-only route. Bare prelude
lookup does not publish those names. The same boundary covers the bounded
`io_provider_dispatch1` through `io_provider_dispatch3` adapters used only by
the standard filesystem and byte facades, the `numeric_int_to_float` and
`numeric_float_to_int` adapters used by the standard numeric modules, and
[`http2_join_with_network_cleanup`](prelude-helpers.md#private-http2-join-adapter)
used by the standard HTTP/2 services.
These routes keep private adapters out of the public prelude surface while
allowing embedded standard-package source to resolve the reserved qualified
route. Publishing a qualified key does not grant every package access to it.
Private compiler-adapter lookup admits the descriptor only when the calling
declaration belongs to the embedded standard package. Application source
cannot resolve the exact qualified spelling, and casing recovery does not use
an unavailable private descriptor as a corrected target.
Public declarations remain separate from these source-less routes. Application
source imports `net` and `observe` from `std` and uses their declared nominal
effects. It imports `num::float` and `num::int` from `std` for the
[pure numeric conversions](standard-library-numeric-constants.md), without
access to their private adapters.

## Limits

Registry publication is all-or-nothing: one invalid descriptor prevents every
provider from becoming visible. Source-less descriptors cannot publish names
that the parser cannot represent, and contextual literals remain unavailable
through bare lookup. These failures use `toolchain.invalid_symbol_case` with
provider details; they never masquerade as source `name.invalid_case` errors.

## References

- Registry validation and publication: `crates/veln-sema/src/source_less_lookup.rs`.
- Descriptor providers: `crates/veln-sema/src/standard_symbols/` and
  `crates/veln-syntax/src/`.
- Application-package rejection for exact and invalid-cased private filesystem
  adapters:
  `examples/specification/check/filesystem-io-private-adapters/`.
- Application-package rejection for exact private numeric conversion adapter
  names: `examples/specification/check/numeric-conversions-rejected/case.toml`.
- Standard-package-only resolution and absent bare prelude names for private
  adapters: `crates/veln-sema/src/standard_symbols/tests.rs`.
