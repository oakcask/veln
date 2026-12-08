---
role: specification
authority: normative
specification-coverage: usage=#usage-and-declaration-forms; behavior=#schemas; limits=#diagnostics
update-when: Veln declarations, expressions, literals, schema syntax, companion sources, executable source grammar, source formatting, syntax-tree or lowered-AST structural preservation, or the AST wire layout changes.
---

# Source Surface

This page specifies implemented source syntax. The executable grammar in
[source-surface-executable.pl](source-surface-executable.pl) and the checked
parser and command cases corroborate the accepted and rejected source forms.

## Usage and declaration forms

This representative shape shows imports, a public effect row, and binary schema fields:

```veln
use stdio

pub fn greet(name: String) -> () effects [stdio]
	stdio::println(name)
end

schema Packet
	format binary
	length: UInt16be
	kind: UInt8
end
```

The sections below explain declarations and source boundaries. The grammar
provides the production notation for these forms.

### Function declaration binders

An ordinary fixed-arity function may declare one or more type binders after
its name. Ordinary type binders precede an optional final effect-row binder:

```veln
fn identity<T>(value: T) -> T
	value
end

fn transform<T, U, effect E>(value: T, callback: fn(T) -> U effects [...E]) -> U effects [...E]
	callback(value)
end
```

The list is nonempty. A trailing comma is accepted. `veln fmt` writes the
binders in their declared order with comma-space separators and omits the
trailing comma. The syntax tree retains each ordinary binder's name and exact
name span. Lowering preserves those binders in declaration order, and the AST
wire form encodes each name and span between the optional function name and the
optional effect binder. A decoder rejects the preceding wire layout rather
than interpreting a function record without that binder vector. The syntax
tree and lowered AST also retain the optional effect binder and use the
complete binder-list span for that binder. This preserves the source behavior
of an effect-only list such as `<effect E>` and applies it to a final effect
binder in a mixed list.

Binder names must be unique across both binder kinds. An effect binder must be
the final entry, and a declaration accepts at most one. Empty lists, ordinary
binders after an effect binder, bounds, applied binder names, placeholders, and
other entry forms are syntax errors. Ordinary type binders are not accepted on
`test` declarations, variadic functions, or `callsite` functions. An
effect-only binder list does not impose those ordinary-generic restrictions:
an effect-only function may retain a variadic parameter or the `callsite`
modifier under the corresponding existing function rules. The
[type specification](types.md#usage-and-annotations) defines how semantic
analysis binds the retained ordinary names and checks a declaration rigidly.
The [explicit direct-call rules](types.md#explicit-generic-direct-calls) define
source-loaded instantiation with a complete ordinary type-argument list,
including visible functions in other modules and dependency packages selected
through imports and module import aliases. A declaration with both ordinary
and effect-row binders uses that same call syntax: `apply<Int, String>(f, 42)`
fixes the ordinary types and infers the row under the
[joint-call rules](types.md#explicit-types-with-an-inferred-effect-row). No
explicit row argument is written. The
[execution rules](execution.md#explicit-generic-call-execution) define its shared
JVM body. For declarations without an effect-row binder, the same unchanged
call grammar supports
[immediate omitted-argument inference](types.md#inferred-generic-direct-calls)
and calls through [transparent local scheme aliases](types.md#local-generic-function-scheme-aliases)
and [public scheme aliases](types.md#public-generic-function-scheme-aliases).
Local aliases use ordinary unannotated single-name `let` bindings. They also
retain joint type/row schemes for complete explicit ordinary calls:
`let f = apply` followed by `f<Int, String>(callback, 42)`. Parentheses and
transitive local aliases preserve that scheme. Public aliases and re-export
chains use the existing `pub fn renamed = identity` form and retain only
ordinary-type schemes without effect-row binders. Neither alias form adds a
binder list to the alias or a new type-application form. Omitted-argument joint
inference, joint public schemes, joint monotype selection, and consumption of
schemes only from compiled package/interface artifacts remain outside that
facility.

Malformed-list recovery retains each binder recognized before the failed
entry. If the failure reaches the parameter-list boundary, parsing resumes at
that function's parameters and preserves the rest of its signature, its body,
and its closing `end`. Recovery distinguishes parentheses nested in a rejected
bound from the declaration's parameter list.

For a rejected colon bound, recovery consumes nested angle-bracket and
parenthesized text but leaves the closing angle owned by the outer declaration
binder list available to close that list. Adjacent `>>` and `>>>` spellings
have the same ownership as separate `>` tokens. Thus, recovery from
`T: Foo<Bar>>` consumes the angle that closes `Foo<Bar>` and retains the angle
that closes the binder list. The parentheses in `T: fn(Int) -> Int>` belong to
the rejected bound rather than the declaration's parameters.

For a rejected applied binder with balanced closing angles, recovery consumes
its nested parentheses and only the closing angles owned by that applied
binder before it resumes at the declaration's parameters. A closing angle that
belongs to the outer declaration binder list remains available to close that
list. For example, the parentheses in `T<Foo(Int) -> Int>` remain part of the
malformed binder entry.

If the applied binder has no balanced closing angle, recovery considers each
complete parenthesized sequence encountered at parenthesis depth zero in the
malformed applied-binder text. It excludes a sequence whose opening `(`
immediately follows `fn`, because that sequence is a function-type parameter
list. Recovery uses the first remaining sequence followed by `->`, `effects`,
`callsite`, a newline, or the end of the file as the declaration's
parameter-list boundary. Nested parenthesized sequences are not candidates.
Thus, an unclosed `T<Int` followed by `(value: Int) -> Int` still preserves
that parameter and return signature. In `T<fn(Int) -> Int(value: Int) -> Int`,
the `(Int)` sequence is excluded and `(value: Int)` is retained as the
declaration's parameter list. This recovery is intentionally bounded rather
than an interpretation of arbitrary malformed type text. If an earlier
eligible outermost sequence satisfies the boundary shape, it is selected and
a later intended parameter list is not retained. If an unclosed list reaches a
newline, the malformed declaration ends there and the next top-level
declaration remains a separate syntax item.
The focused parser diagnostics for these failures are specified by
[Check JSON And Diagnostics](diagnostics-json.md#diagnostic-families).

### Explicit call type arguments

A direct call can apply a comma-separated type-argument list between `<` and
`>` before its value arguments: `identity<Int>(42)`. Nested type arguments,
records, and function types keep their own delimiter boundaries, so their
internal commas do not separate the outer list.

Parsing preserves lexical word boundaries in retained type-argument text. For
example, `identity<fn(Int) -> Int effects [stdio]>(noisy)` retains `Int` and
`effects` as separate words, not the type name `Inteffects`. Formatting retains
that distinction and is stable on a second pass. Adjacent nested angle closers
remain accepted, as in `identity<Vec<Option<Int>>>([])`. The
[type rules](types.md#explicit-generic-direct-calls) define which ordinary
function calls can instantiate these types; parsing a type application alone
does not make its target callable.

Parser preservation and formatter stability are checked in
[`calls_and_generics.rs`](../../crates/veln-syntax/src/tests/calls_and_generics.rs).
The checked
[`callback execution`](../../examples/specification/run/generic-explicit-boundaries/)
corroborates the retained function type and its concrete invocation effects.

### Import alias preservation and formatting

An import can bind an explicit module qualifier with `as` before an optional
package source:

```veln
use transport::net as wire from "std"
```

`as` is contextual in an import and remains an ordinary identifier elsewhere.
The alias is one identifier and must start with an ASCII lowercase letter.
The parser retains uppercase and underscore-led aliases for casing diagnostics.
The contextual spellings `callsite`, `handler`, and `handle` are valid explicit
aliases. When one of those spellings is followed by `::`, the parser retains a
qualified name path. In particular, `handle::member()` is a call path rather
than the start of a `handle ... with ...` expression.

A valid explicit import retains the written target, the explicit alias and its
span, and the optional target package source. The lowered AST also retains the
package that owns the importing source; that origin remains distinct from an
explicit target package. Formatting writes the alias before `from`. A second
formatting pass produces the same source. The syntax tree and lowered AST also
retain the complete declaration span and recovery state. The AST wire layout
serializes that provenance and rejects the preceding layout header, whose
declaration records lack their owner-package fields. Importing-package
provenance was introduced by the earlier wire layout and remains preserved.

Lowered functions, handlers, module values, effects, source types, schemas,
and public aliases retain both their declaring package and module identity.
The AST wire form preserves both identities so declarations from different
packages do not become one declaration merely because their module and name
spellings match.

### Import alias recovery limits

A malformed alias clause recovers at its declaration newline, so the next
import or item remains available, but the recovered import supplies no lookup
binding. Semantic analysis continues after that bounded recovery so retained
target and alias spellings can report casing diagnostics; the recovered import
still cannot contribute a qualifier, exact path, or bare export. Formatting
preserves the malformed declaration text. It does not turn a recovered import
into a valid binding. Reparsing formatted output retains the recovered state,
and another formatting pass is unchanged.

Recovery retains only the provenance parsed before the malformed remainder:

| Malformed declaration shape | Retained explicit alias | Retained package source |
| --- | --- | --- |
| `use a as` | Absent | Absent |
| `use a as from "pkg"` | Absent | `pkg` |
| `use a as "local"` | Absent | Absent |
| `use a as b::c` | `b` | Absent |
| `use a from "pkg" as local` | Absent | `pkg` |
| `use a as b as c` | `b` | Absent |
| `use a as b from` | `b` | Absent |

Missing aliases, non-identifier aliases, trailing alias paths, misplaced or
repeated `as`, and missing package strings all follow this newline-bounded,
non-binding rule. A retained alias or package is diagnostic provenance only.
If a syntax tree contains any recovered import, formatting returns the complete
source text unchanged. This whole-source preservation prevents formatting of
other declarations from turning retained recovery provenance into a binding.

A source `type` declaration may contain zero variants:

```veln
type Empty
end
```

This form declares a named source type without declaring a constructor. It is
valid source syntax, but it cannot supply a variant to a refinement such as
`Empty::Missing`. The [type rules](types.md#compatibility-and-limits) and
[diagnostic contract](diagnostics-json.md#diagnostic-families) define that
semantic boundary.

### Module immutable value declarations

A module item may declare a typed immutable value with
`[pub] let name: Type = initializer`. The annotation and initializer are
required, and the declaration has no closing `end`. A physical newline or the
end of the source terminates the declaration. A following module item requires
a physical newline. The name must be one ordinary identifier that starts with
an ASCII lowercase letter. Contextual and reserved spellings, including
`callsite`, `handle`, `handler`, `true`, and `false`, are rejected. A wildcard,
hole name, destructuring pattern, constructor pattern, or declaration type
parameter is rejected. Recovery preserves the next module item after any of
these failures.

The initializer uses the same expression continuation and record-literal
syntax as expressions in function bodies. Delimited records, lists, and calls
may therefore span lines. The formatter writes the declaration at module
indentation and applies the ordinary canonical type and expression layout.

The syntax tree and lowered AST preserve the declaration's visibility, name,
written annotation, exact annotation span, structured type paths and
refinements, initializer, and source spans. The lowered AST also records the
declaring package and module identity. The AST wire layout serializes the
annotation span, both identities, and the optional compiler-owned standard
scalar marker. Source lowering never creates that marker; the embedded
standard-library build assigns it only to the reserved private bridge
declarations used by the numeric constants.
Incompatible older layout headers are rejected rather than decoded with an
older module-value record shape.

This source form remains subject to semantic validation before execution.
Semantic analysis checks the written annotation and finite-data initializer,
resolves same-module and imported references, enforces package-aware
declaration identity and visibility, and rejects initializer cycles across
package sources.
`veln fmt` accepts and formats a valid declaration, while `veln check` and
commands that require checked code accept it after semantic validation.
Checked core and typed IR retain declarations, finite initializer trees, and
selected package-aware reference identities. Runtime reads materialize the
selected finite initializer data without invoking user code.

### Declaration and expression inventory

- Optional source-written `mod` headers, source path derived local module
  identity, local and external package imports, `.test.veln` test companion
  source classification, fixed-arity functions with ordinary type binders and
  an optional final effect-row binder,
  tests, source ADT type declarations, schema declarations, nominal effect
  operation declarations, lexical handler declarations, public member
  aliases, canonical `#` comments, `##`
  documentation comments, doctests, ADR-lite metadata, and manifest dependency
  metadata plus `[lib].exports` source-file exports: this page.
- Private and public typed module immutable value declarations, including
  multiline initializer syntax and malformed-declaration recovery: this page.
- Expression forms, constructors, records, dictionaries, vecs, matches,
  `if` / `else if` / `else` expressions, pipelines, ordinary and variadic
  calls, function type effect rows with final `...E` tails, `perform`
  operation expressions, `handle ... with ...` expressions, standard channel
  calls, zero-argument task spawns, one-context `task::spawn_with` calls, and
  method-call diagnostics, and the source boundary of executable `begin` and
  `defer` forms: this page.
- Contract predicate grammar: this page.
- Call-site-aware function declarations and their built-in local:
  [call-site-declarations.md](call-site-declarations.md).
- Identifier casing for source-written module headers, ADT types,
  constructors, functions, tests, public aliases, bindings, parser recovery,
  and selected-command reachability:
  [names-effects.md](names-effects.md).
- Formatter layout and canonical comment spelling:
  [command-fmt.md](command-fmt.md).

### Conditional expressions

An `if` has a `Bool` condition and a nonempty direct body in each written
branch. An `else if` adds another condition and body; `else` supplies a final
body. Separate each header from its body with a logical newline. Each body
accepts expression lines, local `let`, and both `defer` forms. At the current
nesting level, `else if`, `else`, and `end` delimit branches; nested expressions
consume their own delimiters. Leading indentation does not determine membership.
As with cleanup bodies, a final line may end immediately before a branch
separator or closing `end`; canonical formatting puts delimiters on their own
lines.

```veln
fn act(flag: Bool) -> ()
	if flag
		let value = 1
		defer ()
		let copied = value
		()
	end
end
```

Each selected branch is a separate lexical and cleanup scope. Evaluate its
lines in source order. The final expression supplies the result; a final
`let` or `defer` supplies `()`. Locals are visible only to later lines of that
body, not to sibling branches, later conditions, or code after the conditional.
Existing duplicate-binding rules still apply. Evaluate the result once before
running registered cleanup in reverse order, then leave the branch. An
explicit `begin ... end` remains an independent inner scope; neither parsing
nor formatting flattens it.

Evaluate conditions in source order until one is true, and evaluate only its
body. Non-selected branches neither evaluate nor register cleanup. The final
`else` is optional; its omission means a unit-valued fallback, not an empty
written branch. Every written branch without a final `else` must have type
`()`, even when the conditional's value is discarded. The
[type rules](types.md#inference-rules) enforce that restriction after parsing.
When all conditions are false and `else` is omitted, return `()` without
entering a branch. The [`direct-conditional-bodies`](../../examples/specification/run/direct-conditional-bodies/)
checks sequential evaluation, result capture, implicit and explicit cleanup
boundaries, and early exit. Match arms and handler clauses still take one
expression after `=>`; a bare newline does not introduce a statement sequence.

Reject empty or comment-only written branches, missing conditions, and missing
`end`. In particular, `else` followed by `end` is not an omitted fallback. Nested
`if`, `begin`, and expressions in match arms consume their own delimiters;
leading indentation does not determine ownership. A later call argument's
match arm does not delimit an earlier conditional argument, as checked by
[`conditional-arguments`](../../examples/specification/check/conditional-arguments/).

After a complete conditional, a call such as `handler()` remains a following
expression in the enclosing function, including when a local `let` with or
without a type annotation separates the conditional and the call. The contextual
identifier `handler` does not by itself start a handler declaration. This
distinction applies with an omitted or explicit final `else` and with leading
indentation removed. The
[`contextual-call example`](../../examples/specification/check/conditional-following-handler-call/)
checks that these valid sources produce no diagnostics.

When a conditional inside a function has only one closing `end` before the
next function or handler declaration, recovery reserves it for the enclosing
function and diagnoses the conditional's missing `end`. The following
declaration remains an independent item and the lossless token sequence is
preserved. A following handler declaration retains this boundary when its name
is an ordinary identifier or one of the contextual names `handler`, `callsite`,
and `handle`. The [diagnostic contract](diagnostics-json.md#diagnostic-families)
defines the reported ID and span for both fallback spellings.

Incomplete operands in a direct body's `let` or short `defer` remain syntax
errors, even when input ends without a final newline. In particular, an
unfinished `perform Effect::operation(...)` does not consume a following
sibling branch as its argument list. Recovery preserves that branch, a
following declaration, and the lossless source tokens. The
[diagnostic contract](diagnostics-json.md#diagnostic-families) specifies missing
path and argument-delimiter diagnostics.

Formatting preserves both an omitted fallback and a written `else` containing `()`. The
[`unit-conditionals`](../../examples/specification/run/unit-conditionals/)
checks selection, no-op fallback, explicit-scope cleanup, and early propagation;
its [`unit-conditionals`](../../examples/specification/check/unit-conditionals/)
checks unit and condition typing.

### Cleanup-region forms

`begin` is a value-producing expression whose body introduces a lexical scope.
Its body accepts the same direct body-line kinds as a function or test. The
last expression or `let` initializer in a `begin` body may share its physical
line with the closing `end`; the same rule applies inside a `defer` nested in
that body. The closing token still delimits the body, and adjacent expressions
without a newline remain invalid. The `begin` header requires a newline before
its body. A `defer` statement is a direct body line of a function, test,
conditional branch, `begin`, or handled block; a deferred block itself also
accepts body lines, subject to the
[prohibition on nested cleanup registration](types.md#inference-rules).
It has two forms:

- `defer Expr` takes one expression starting on the same logical line. It is a
  statement, not an expression, and does not absorb the next independent body
  line. An expression may span lines using its existing delimiters, including
  `defer begin ... end`, `defer if ... else ... end`, and
  `defer match ... end`. Only the expression's own closing delimiter is needed.
  Call arguments and grouped operands may also span lines in every direct
  body position, including inside `begin` and handled blocks.
- `defer` immediately followed by a logical newline opens a block ending in
  `end`. A trailing header comment does not suppress the newline. Blank and
  comment-only lines belong to that block, and an empty block remains valid.

A short operand must be an expression; a bare `let` is not allowed. Both forms
have the same unit-result, binding-snapshot, effect, and cleanup rules, as if
one expression had been written inside a deferred block. Neither spelling
adds an enclosing cleanup scope. Both are canonical, and formatting does not
expand or collapse them. The checked
paired defer example at `examples/specification/run/paired-defer-timing/`
shows delayed argument evaluation and registration-point shadowing.

The syntax tree retains whether each `defer` uses an expression or block form,
its keyword span, deferred-computation span, complete statement span, and
lossless tokens. For a short form, the deferred-computation span covers only
the operand. Lowering represents that operand as the sole expression body
line of a deferred block; the lowered AST and its wire form preserve these
spans and the operand structure, not a separate expression/block form flag.
Both forms use the same deferred-block wire layout.

A `defer` token in an expression position
reports `parse.expected_expression` at that token. Recovery skips the invalid
token without consuming a following declaration boundary. `begin` and block
`defer` require a closing `end`. A missing closing delimiter reports `parse.begin_missing_end`
or `parse.defer_missing_end`. Recovery leaves an enclosing declaration's
closing `end` available to that declaration. Within an `if` or `match`, it also
leaves the following `else` branch or match arm available to the enclosing
expression. It preserves the next top-level declaration as a separate item,
including when nested cleanup forms are both unterminated. The lossless tree
retains every source token. At most 128 `begin`, block `defer`, handled-block,
and `if` cleanup constructs may be nested in total; these forms share the limit.
An `else if` remains part of its conditional, not an additional nested scope. The
next level reports `parse.cleanup_nesting_limit` without aborting lossless-tree
construction. Formatting a file that exceeds this limit reports the parse
failure and leaves the file unchanged.

After a missing cleanup `end`, recovery preserves a following private typed
module `let` as a separate item regardless of indentation when its initializer
is followed by another top-level item or reaches the end of the source without
just closing a block. A private typed `let` remains local when its initializer
is followed by the enclosing declaration's `end`, or when the source ends
immediately after the initializer closes a block. A following public typed
module `let` remains a separate item. A malformed public module `let` candidate
also remains a separate item, reports its own declaration diagnostic, and does
not consume the next module item. After a properly closed cleanup region, a
following typed or untyped local `let` remains in the enclosing function or
test body instead of being promoted to a module item.

The [type rules](types.md#inference-rules), [effect boundary](effects.md#effect-labels),
and [binding visibility](name-resolution.md#value-calls-and-shadowing) are
specified by their focused pages. Formatter behavior is specified by the
[format command](command-fmt.md#formatting-rules). LSP and MCP navigation are
specified by [editor support](editor-support.md#lsp-navigation-formatting-and-rename)
and [saved workspace navigation](mcp.md#saved-workspace-navigation).

Parser and formatter tests in
[`paired_forms.rs`](../../crates/veln-syntax/src/tests/deferred_cleanup/paired_forms.rs)
check form selection, leading-whitespace independence, malformed-operand
recovery, lossless tokens, and canonical-form retention. The focused
[`multiline_operands.rs`](../../crates/veln-syntax/src/tests/deferred_cleanup/multiline_operands.rs)
tests check call and grouped operand boundaries across direct body positions,
including with leading indentation removed. AST tests in
[`wire_round_trip.rs`](../../crates/veln-ast/src/tests/wire_round_trip.rs)
check lowered operand structure and source spans across serialization.

These forms have a public static, tooling, and executable surface. The
[execution boundary](execution.md#runtime-readiness-and-host-boundaries)
specifies cleanup ordering, failure precedence, task cancellation, and runtime
limits.

### Variant-refinement-shaped type text

Type positions recognize a structural variant alternative as a named ADT base,
optional type arguments, and an `::` plus an ASCII-uppercase final segment.
Without type arguments, the base leaf must start with an ASCII uppercase
letter. Type arguments make the refinement shape explicit, so a generic base
leaf with other casing is preserved for semantic casing recovery instead of
being discarded as ordinary named-type text. Qualifier segments before the
base leaf do not have a structural casing restriction. A `|` joins complete
alternatives into one structural union:

```veln
fn transition(
	state: protocol::State::Ready | protocol::State::Closed,
) -> Result<Int, Error>::Ok
	state
end
```

The same structure is recognized in function, test, effect-operation, and
handler parameter or return types; ADT payload and schema fields; local
annotations; nested record and function types; generic arguments; and explicit
call type arguments. The syntax tree and lowered AST preserve the written base
paths, type arguments, final segments, alternative order, duplicates, and
source spans. Encoding and decoding the lowered AST through its wire format
preserves that structure and those spans.

For each named or positional ADT payload field, the syntax tree and lowered
AST preserve whether the source used a named field or a positional field and
preserve a type span that selects only the written type text. The complete
field span remains separate. The current wire layout serializes the field form
and both spans. It rejects the preceding layout header instead of decoding
bytes whose payload-field records lack the field-form marker.

Type arguments belong before the final segment. Each side of `|` must be a
complete structural alternative, and `|>` remains the pipeline token rather
than a type separator. In a non-generic multi-segment spelling, the last
segment is the final variant and every preceding segment is the qualified base.
An otherwise ordinary qualified generic type such as
`Alias::Container<Int>` remains a named type for later name and casing
analysis. A non-generic path such as `protocol::state::Ready`, whose
prospective base leaf is not uppercase, also remains named type text rather
than becoming refinement syntax. In contrast,
`protocol::state<Int>::Ready` is preserved as a structural refinement so later
analysis can report and recover the invalid base-leaf casing. Once type
arguments before `::Variant` make the refinement structure explicit, further
type arguments after that final segment are malformed.

A non-generic path whose prospective base and final segments both start with
ASCII lowercase letters, such as `state::ready`, remains ordinary named-type
text in the syntax tree. The parser also preserves it as a resolution-dependent
refinement candidate. The parser does not report a refinement diagnostic for
that candidate. If semantic analysis selects a uniquely initial-case-recovered
base, the candidate becomes an invalid refinement and the
diagnostic pipeline emits `parse.variant_refinement_type` before its semantic
diagnostics. Without that base selection, the path remains an ordinary named
type and does not acquire a refinement diagnostic.

Adjacent closing angle brackets close the innermost type arguments first.
Thus `sink<List<State::Ready>>(value)` is valid: the first `>` closes `List`
and the second closes the call's explicit type arguments. In
`sink<State::Ready>>(value)`, the second `>` is surplus and remains part of the
recovered source.

#### Malformed variant-refinement forms

The parser reports `parse.variant_refinement_type` for these structurally
selected malformed forms:

- an incomplete union alternative;
- a missing base or final segment;
- a lowercase final segment;
- an empty or misplaced type argument;
- a missing generic closer;
- a surplus generic closer before or after the final variant;
- a segment following a generic base's final variant;
- adjacent type text outside the completed structural position; or
- `|>` between alternatives.

The parser preserves a lossless tree for diagnostics and formatting recovery.
A structurally complete refinement whose final segment starts with an ASCII
lowercase letter also retains its refinement metadata for semantic diagnostic
recovery. The lowercase segment remains rejected syntax, including when the
base has type arguments, and recovery cannot make the annotation valid. If the
same source has any unrelated parse diagnostic, that source remains excluded
from semantic analysis. A resolution-dependent non-generic lowercase candidate
uses the delayed diagnostic boundary described above instead of a parser
diagnostic. A final segment whose initial is neither ASCII uppercase nor ASCII
lowercase, such as `_ready`, reports the parser diagnostic without retaining
refinement metadata and blocks semantic analysis of that source.

Nesting beyond 256 containing generic-argument boundaries reports the same
diagnostic and does not prevent lossless-tree construction.

Structural recognition does not prove that a base names an ADT, that its final
segment names a variant, or that union alternatives name the same instantiated
ADT. The [type-system limits](types.md#compatibility-and-limits) distinguish
this parser contract from semantic variant-refinement support.

## Test companion sources

A path ending exactly in `.test.veln` is a test companion. Its target is the
same-directory path formed by removing `.test`. It has its own path-derived
module identity. Chained names such as `math.test.test.veln` are invalid and
`_test.veln` integration modules remain ordinary sources. Documentation
selection excludes exact companions, whether discovered or explicitly named.

The target must exist in the same package for `check` and `test`. With an
explicit `use` of that exact target, a companion may qualify private target
functions, module immutable values in value positions, source ADT types and
constructors, schemas in schema positions, nominal effects in effect
positions, and handlers in `handle` expressions. The permission is
exact-target and non-transitive: bare names, wrong targets, missing imports,
integration modules, and external packages do not gain it.

Companions cannot declare public functions, effects, handlers, types, public
variants, schemas, or public aliases. A manifest `[lib].exports` cannot publish
a companion. Top-level `codec` declarations remain rejected by
`parse.codec_declaration_removed` before companion validation. Missing, chained,
public-declaration, and manifest-export boundaries are diagnosed before
execution. Public declarations report `module.companion_public_declaration`.

## Integer Literals

`Int` literals accept decimal digits, lowercase `0b` plus binary digits, or
lowercase `0x` plus mixed-case hexadecimal digits. All three spellings use the
same nonnegative range through `9223372036854775807` and compare or match by
value. Leading zeroes, radix prefixes, and hexadecimal digit case are retained
by formatting.

Malformed prefixed candidates remain one token. Missing or invalid digits,
uppercase prefixes, separators, and out-of-range values produce one focused
literal diagnostic at the failed source fact. A binary candidate remains an
integer candidate when it contains `p` or `P`: for example, `0b1p0` reports
`parse.integer_literal` for the invalid `p` digit, while `0B1P0` reports the
unsupported uppercase prefix. Hexadecimal candidates with a radix point or
`p`/`P` marker are Float candidates instead. The same rule applies in
expression, pattern, schema, formatter, and diagnostic contexts.

## Float Literals

`Float` literals accept dotted decimal, decimal exponent, and hexadecimal
binary-exponent spellings. A decimal spelling is digits on both sides of a
point with an optional `e`/`E` exponent, or decimal digits followed by a
required exponent. A hexadecimal spelling starts with lowercase `0x`, has at
least one mixed-case hexadecimal significand digit on at least one side of an
optional point, and has a required `p`/`P` exponent. An exponent has an
optional sign and at least one decimal digit. Thus `1.5`, `1e3`, `1.25E-2`,
`0x1.8p+1`, `0x.8P1`, and `0x1.p0` are Float literals, while plain `123` and
`0x1e2` remain Int literals.

Decimal `e`/`E` exponents scale the exact significand by a power of ten.
Hexadecimal `p`/`P` exponents scale the exact significand by a power of two.
The exact written value is rounded once to binary64 with round-to-nearest,
ties-to-even. The same converted value is used in ordinary expressions,
Float-literal patterns, and contract predicates. Formatting preserves the
accepted spelling and keeps a leading unary minus separate. A valid exponent
ends after its exponent digits, so `1e2+3.0` and `0x1p2+3.0` are additions.
Missing exponent digits, suffixes, separators, leading-dot decimal forms,
trailing-dot decimal forms, a hexadecimal point without `p`/`P`, and uppercase
`0X` remain unsupported. Each malformed exponent candidate remains one token
and reports `parse.float_literal` at its complete span.

`nan`, `inf`, and `infinity` are identifiers rather than Float tokens. They
continue through ordinary name resolution unless a declaration gives them a
meaning.

Zero and finite subnormal results are valid, including zero with an exponent
too large for a host integer. A nonzero source value that would round to
infinity or zero reports `parse.float_literal` at the complete literal span. A
leading minus remains unary negation, so negating any zero spelling produces
negative zero. The checked command examples corroborate decimal and
hexadecimal expressions, patterns, contracts, integer and addition boundaries,
subnormal values, signed zero, malformed candidates, overflow, and
nonzero-to-zero underflow.

The lowered AST preserves both the source spelling and the conversion result
for each Float expression or pattern. An accepted literal carries its binary64
bits. A rejected literal carries its invalid-syntax, overflow, or underflow
result so diagnostic recovery can cross the public lowering boundary without
inventing a value. Contract and `satisfy` predicate-token records retain the
optional conversion result for each Float token. The AST wire form serializes
the spellings and tagged results. The current wire header is `VLNAST31`, and
the decoder rejects the preceding layout. Conditional AST nodes and their wire
form also preserve whether a final `else` was written, along with the written
branch bodies and source spans. Direct bodies have a distinct `BranchBody`
node in syntax and surface AST, including body-line and block spans; explicit
`Begin` nodes remain distinct. Wire round trips retain this distinction. An omitted branch is not a synthetic
source child. AST round-trip tests cover these structural distinctions as well
as Float spelling and conversion results.

## Integer Bitwise Tokens

Expressions accept unary `~` and binary `&`, `|`, `^`, `<<`, `>>`, and
`>>>`. Lexing chooses the longest token, preserving `|>` as pipeline and
distinguishing `>>>`, `>>`, `>=`, and `>`. Adjacent closing angles in nested
generic types remain type delimiters rather than shift expressions.

## Schemas

A schema declaration is `schema Name ... end` or `pub schema Name ... end`.
A single `format binary` clause, when present, precedes every field and
validation clause. Without that clause, fields use format-neutral types. A
field has `name: Type` and may have a field-local `where` predicate. One
schema-level `validate` predicate may follow the fields in either a
format-neutral or binary schema.

### Format-neutral fields

Decode and encode expose a schema-local visible record only when every
recursively visited field and constructor payload is an eligible visible shape.
The scalar leaves are `Int`, `Bool`, `Float`, and `String`. Containers are
anonymous records, `Option<T>`, `List<T>`,
`Vec<T>`, `Dict<String, T>`, and `Result<Ok, Err>`. Same-package, same-module
source ADTs and public imported source ADTs are eligible when every constructor
payload also has an eligible shape. A qualified imported ADT is selected from
the import target package. A same-spelled ADT in another package cannot supply
its visibility or payload shape. Each selected package identity is checked
independently, so source loading order and the eligibility of a namesake ADT do
not change the result. Both directions also accept singleton and finite-set
refinements of those ADTs recursively through the same containers and through
composed format-neutral schemas. Decode retains each refinement in the helper
parameter and successful result instead of strengthening a base ADT after the
call. Field-predicate name validation uses the same retained field shape.

Only source-declared ADTs are eligible for these refinement fields. A finite
compiler-provided source-less ADT remains usable in an ordinary refinement
annotation, but a refinement such as `Option<Int>::Some` prevents the schema
from publishing a format-neutral encode helper. An ordinary container such as
`Option<Result<Int, String>>` remains eligible when its recursively visited
arguments satisfy the field rules.

A private constructor can appear only in a private schema declared by its own
package and module. The exact test companion may explicitly import that target
and decode or encode through the target's private schema with the private
constructor. A same-spelled module in another package does not gain private
access. A public schema boundary and an ordinary imported schema user cannot
expose a private constructor through a generated helper. Direction-specific
eligibility checks apply to the constructors written in nested singleton and
finite-set refinements before a singleton or complete set is normalized to
another type form. Provider-backed opaque ADTs do not become eligible
refinements. Private imports other than exact-companion access, missing or
wrong-kind targets, and unsupported ADT payloads are declaration errors. Decode
and encode otherwise share this vocabulary but differ in recursive generic
stopping: decode may accept a repeated source ADT descriptor with changed
instantiated arguments; encode checks newly introduced arguments and rejects
unsupported leaves. There is no separate container-depth limit.

### Binary fields

Binary fields use lowercase unsigned primitives such as `uint16be`,
compatibility spellings such as `UInt16be`, and reserved-bit forms `uint... reserves <value>`
and `ReservedBits(width, value)`. They also support legacy
`Repeat(count, Payload)`, canonical `[Payload; count]`, nested binary schemas,
recursive anonymous records whose leaves are exact-width unsigned primitives,
`ByteView(length)`, and closed or extension dispatch. Binary-only forms are
available only in `format binary` schemas.

A canonical repeat writes the payload type before `;` and the count after it.
The count may be an earlier visible count field or implemented arithmetic over
earlier count fields. Payloads may be exact-width primitives, lowercase
compatibility primitives, nested schemas, `ByteView(length_field)`, or
`ByteView(left_length - right_length)`. Repeated and dispatch payloads accept
the same lowercase primitive and supported reserved-bit spellings as direct
fields. Direct dispatch accepts subbyte `uint1 reserves 0` through
`uint7 reserves 127` when the value fits. `veln fmt` canonicalizes supported
compatibility spellings to lowercase schema vocabulary.

### Composition, records, and references

Type text resolves ordinary type and schema namespaces independently. A unique
schema or schema alias composes its schema-local record under the written field
binding; target fields are not injected as unqualified names. Same-module
private/public targets and public imported targets or aliases are supported.
Full imported paths take precedence over local import qualifiers. An explicit
alias supplies its own qualifier, while an unaliased import supplies its
implicit leaf qualifier. Colliding workspace qualifiers remain unresolved
regardless of import order. Format-neutral schemas may compose only
format-neutral targets; binary schemas only binary targets. Missing, private,
wrong-kind, ambiguous, incompatible, cyclic, duplicate-binding,
forward-reference, and direction-specific helper failures are declaration
errors. The private-target case has one exception: an exact test companion with
an explicit import may compose a private schema from its target module. This
access does not extend to another module or package.

Anonymous binary records expose nested schema-local records when every leaf is an
exact-width unsigned primitive. Sibling nested records at one level are allowed.
Later repeat counts, byte-view lengths, and dispatch tags or lengths may refer
to an earlier decoded visible `Int`, including a composed path such as
`header.length`. A field predicate may refer to the field being checked or an
earlier decoded visible `Int` or `Bool`. Schema validation may refer to any
decoded visible `Int` or `Bool`. A referenced root binding must already be
decoded.

### Schema operations

`decode SchemaName from view at base_offset` accepts an eligible binary schema,
`ByteView`, and `ByteOffset`, and returns `DecodeStep<T>` for the schema-local
record. `encode SchemaName from value` accepts that record and returns
`Result<ByteChunk, EncodeError>`. For format-neutral schemas the operations
use `Result<T, String>` and do not produce binary bytes. Bare operation paths
resolve only to same-module schemas; qualified public schemas and public aliases
are available through written imports. An exact test companion may also use an
explicitly imported private schema from its target module, including a decode
or encode operation whose schema-local record contains a private refinement
admitted by the format-neutral field rules. A written import does not create a
bare schema operation path. Generated helper names are implementation details.

`validate SchemaName from value at base_offset` accepts a format-neutral schema
with at least one reachable refinement or predicate. Refinement-bearing
positions are record fields of that schema, nested
anonymous record fields, or fields of recursively composed format-neutral
schemas. A refinement-bearing position can also occur in a payload of a source
ADT reached from one of those fields. These positions may pass
through `Option<T>`, `Result<T, E>`, `List<T>`, `Vec<T>`, and
`Dict<String, T>` in any supported nesting. Each terminal position contains a
singleton or finite-set source-ADT refinement.
These container names and the dictionary key name must resolve to declarations
owned by the toolchain standard package. A source ADT with the same name is not
a validation container or a string dictionary key, including one declared by
an application-owned module named `std::prelude`.
The value is checked against the schema-local record after recursively
replacing each supported refinement with its base ADT while preserving every
record shape, container identity, source-ADT identity, and generic argument
position, and `base_offset` must be `ByteOffset`. The result is
`Result<SchemaRecord, DecodeError>` with the refinements retained. A
predicate-only schema has the same input and successful result record type.
Field-local and schema-level predicates are supported in every reachable
composed format-neutral schema. Other supported
fields may contain unrefined containers, which runtime validation preserves
without traversing. Composed branches and anonymous record branches without
refinements are also preserved, but composed branches still participate in the
recursive static eligibility check. A dictionary on a refinement path must use
`String` keys. Every reachable source-ADT constructor and payload type must be
visible from its use position and have a supported format-neutral shape. The
source-ADT payload graph may use direct or mutual recursive edges when every
return to an active source ADT uses the same instantiated type arguments.
An outer constructor refinement applies to that ADT occurrence only. A
recursive payload whose declared type is the unrefined ADT does not inherit the
outer constructor set. A constructor refinement written on the recursive
payload type applies at that payload occurrence and at later recursive
occurrences where the payload declaration repeats it. Refinements in
instantiated generic arguments also apply at their own positions.
Generic-expanding recursion is not eligible because it has no finite validation
shape. Binary schemas are
also not eligible. The value and offset expressions are evaluated once, in
that order. Schema-path lookup,
public aliases, and exact-companion private access follow the decode and encode
rules above. This expression use of `validate` is distinct from a schema-body
validation predicate.

The schema path is required. `validate from value at base_offset` reports
`parse.schema_validate_expression` with `schema path` as the expected input and
is not accepted source. Parser recovery retains the validation expression and
its value and offset operands so syntax formatting and later source tooling can
preserve the surrounding structure.

## Codecs

Top-level `codec Name for Schema directions...` and
`pub codec Name for Schema directions...` declarations are not accepted source
syntax. The parser reports `parse.codec_declaration_removed` at the `codec`
token and directs source toward ordinary functions plus explicit
`decode Schema from view at base_offset` and `encode Schema from value`
expressions.

## Diagnostics

Schema-level `map to` clauses, selected mappings, mapping assignments, and
`inverse` projection annotations are not source syntax; the parser reports
`parse.schema_mapping_removed` at `map`. Top-level `codec` declarations report
`parse.codec_declaration_removed` at `codec` and callers use ordinary functions
with explicit schema operations instead.

Schema diagnostics cover format placement, primitive kind, field and schema
predicates, dispatch payload eligibility, schema-path resolution, and helper
availability. References for repeat counts, `ByteView` lengths, dispatch tags,
and extension-dispatch tags or lengths must name earlier decoded visible
`Int` fields in the same schema. Invalid references report
`schema.repeat_reference`, `schema.byte_view_reference`, or
`schema.dispatch_reference` at the failed reference.

## Executable Grammar

The grammar below is the compact source contract. Parser implementation and
the source-surface grammar artifact must agree with these productions. The
productions describe accepted form. The cleanup nesting resource limit is the
prose contract above. The remainder predicate resource limit is the prose
contract below and is enforced by the executable grammar.

The `%` binary operator is accepted in ordinary expressions, function and
test contract predicates, and hole `satisfy` predicates. Schema field and
schema-level validation predicates still reject `%`. The
[operator](types.md#operators-and-diagnostics), [contract](contracts.md), and
[hole](holes.md#satisfy-syntax-and-binding) pages define typing, evaluation, and
repair-analysis behavior for the accepted forms.

When a function or test contract predicate or a hole `satisfy` predicate
contains `%`, at most 128 opening parentheses may be simultaneously unmatched
in that predicate root. The count includes call parentheses and parentheses in
a Boolean branch that does not contain `%`. The next opening parenthesis makes
the source form invalid. This limit does not apply to predicates without `%`,
ordinary expressions, or schema predicates.

A handler declaration requires `for` between its parameter list and its one
nominal effect target. The former `handles` spelling is an ordinary identifier,
so it may be used wherever the corresponding identifier casing rules permit.
Using it as the handler separator is rejected with `for` as the expected token.
When `for` is missing, a following member path remains the recovered effect
target. This includes the bare target `handles` and a qualified target that
starts with `handles::`. If `handles` is instead followed by another identifier
that can start the target, recovery rejects the first `handles` as the former
separator and retains the following member path as the target. Both forms keep
the optional retained-effect list and the boundary of the next declaration.

A `match` arm has one expression after `=>`. Blank and comment-only lines
may separate arms or precede the closing `end`; they do not add expressions
to an arm.

A lexical handler expression has three source forms. The existing
`handle Expr with Handler(arguments)` form applies one handler without a
closing `end`. The short form remains one expression when a physical newline,
with or without a trailing comment, precedes `with` while an outer grouping
delimiter remains open and no `begin`, `match`, `if`, or handler block opened
during collection of that handled expression remains open. An enclosing
function, test, or direct `defer` body is outside that expression collection
and does not by itself prevent the continuation. An expression block opened
within the handled expression keeps the newline as a body boundary even inside
parentheses, brackets, or braces. Without an eligible grouping delimiter, a
newline after the handled expression does not continue the short form. An
expression body can instead put a newline after `with`, then write one or more
handler applications on separate lines and close the list with `end`. The
newline before `with` may occur inside an eligible grouping delimiter for this
terminated form. A handled block starts with a newline after `handle`, contains
an ordinary body, and uses the same newline-separated handler list. Entries
are separated by commas; the final comma is optional. Blank lines and comments
may occur between entries under the ordinary trivia rules. The list form
rejects an empty list, a missing comma, a handler application without
parentheses, or a missing closing `end`.
A short handler application can also break between its name and `(` while
an outer grouping delimiter remains open and no expression block remains
open. For example, `(handle value() with handler # application` followed by
a newline and `())` is accepted. Without that grouping delimiter, or inside
a terminated handler list, the name and `(` must stay on the same line.
Recovery leaves an enclosing declaration's `end` and the following top-level
item available to their owners. `handle::member()`
remains a qualified call path rather than a handler expression. The contextual
name `handler` remains available as a bare or qualified handler application in
a terminated list. An unclosed handler-argument delimiter does not take
ownership of the terminated list's `end` or the enclosing declaration's `end`;
recovery also stops before a following top-level declaration. A following
handler declaration remains a top-level recovery boundary.

All three forms remain accepted after formatting. The
[format command](command-fmt.md#formatting-rules) defines when a directly
nested chain of short forms, or a chain that mixes short and terminated
expression-body forms, is rewritten as one terminated expression-body list
and when a direct terminal `begin` or innermost handled block is rewritten as
one terminated block-body list without removing its explicit scope. A
short-only or mixed short/terminated chain with an ordinary terminal expression
can remain eligible when trailing comments belong to the handled body or
handler applications. A single short handler with those comments also migrates
to a terminated expression-body list. A comment-free single short handler
around an ordinary expression remains short. The rewrite keeps those comments
with their source subjects, including when the ordinary body has its own
multiline delimiters.
A comment on a grouping delimiter or another token removed by flattening
leaves the complete file unchanged instead. The format command defines the
additional ownership-preserving retention boundaries. A directly nested chain
ending in `begin Body end`, or with an existing innermost handled block, can
also migrate with comments under the format command's block-chain ownership
and destination-validity rules. Unsupported entry-internal comment owners,
such as an opening argument delimiter, keep the complete file byte-for-byte
unchanged instead of moving the comment to another entry or the new block.
Body regions do not authorize arbitrary internal comment owners. Unsupported
branch and boundary comments in an `if`, leading `match`-pattern comments,
and nested handler entry-delimiter comments also require whole-file retention.
This applies inside body statements, other expressions, and retained `begin`
or terminated-handler contexts. Supported body-line, entry, and retained-boundary
comments inside a terminated handler context keep their subjects and do not
prevent the enclosing chain from migrating. An uncommented conditional, match,
or nested handler does not itself prevent migration alongside supported
body-line comments. The [format command](command-fmt.md#block-chain-comment-ownership) defines these
comment-ownership boundaries. A candidate that cannot parse in the destination
handler list also keeps the complete file unchanged. The block remains explicit
even when it contains only one expression. A single handler around `begin`
keeps its expression form. A direct terminal delimited `match` can also become
the block's sole expression without losing its delimiters. Short-only and mixed
chains of at least two handler forms support this migration with comments on
the match, arms, entries, and contexts under the
[format command's ownership rules](command-fmt.md#formatting-rules). Unsupported
owners keep the whole file unchanged; this does not make leading pattern
comments inside arbitrary block or context expressions eligible. The format
command also defines the context closing-`end` retention boundary: ordinary
`begin` comment continuation does not authorize moving such a comment onto a
handler entry during terminal-match migration. The terminal
match retains its delimiters even if it is a boolean match that would normally
format as `if`. The same delimiter retention applies when a commented match is
already the sole expression of a handled block. That existing block requires
retained comment owners across the complete handler, including its entries
and context expressions, not only inside the match. An unsupported owner
keeps the complete file byte-for-byte unchanged, including unrelated declarations
and the presence or absence of a final newline. For example, this applies to a
comment on a removable scrutinee grouping delimiter or an unsupported argument
delimiter in a handler entry. If outer short handlers or terminated
expression-body lists merge into that block, the same ownership rules cover
all merged entries and their contexts, not only the existing block's entries.
An unsupported owner in an outer context therefore also keeps the complete
file unchanged. Supported comments on the inner block's retained `with` and
closing `end` still allow formatting; comments on disappearing outer boundaries
do not. The
[format command's retention rules](command-fmt.md#formatting-rules) apply to both
boolean and non-boolean matches. Matches nested in its scrutinee,
arm values, or handler contexts keep their independent formatting boundaries;
retaining the terminal match does not authorize comment-moving rewrites there.
A direct terminal delimited `if ... else ... end` can become the sole expression
in the same way, including for a single short handler or terminated
expression-body list and directly nested chains of either form. Supported
comments on conditions, branch values, `if`/`else if`/`else`/`end` boundaries,
entries, and retained contexts keep their subjects. The same ownership checks
apply when the conditional is already the sole expression of a handled block.
Grouping-delimiter, disappearing-boundary, enclosing-separator, and unsupported
internal comments keep the complete file byte-for-byte unchanged, including
unrelated declarations and final-newline presence. The file also remains
unchanged if formatting a condition, branch, or context argument would move
another subject's comment from the same physical line. This includes conflicts
between context arguments, not just comments on a retained conditional boundary
or a following context. The check covers every entry, including outer entries
merged into an existing sole-conditional handler block. A context's `begin`
closing-`end` comment also keeps the file unchanged if formatting would move it
outside that `begin`, including in merged outer entries and nested handler
context arguments. A terminated handler can shield a closing comment in its
block body, but not in its entries' context arguments. Sharing a line without
an ownership conflict does not itself prevent migration. This dedicated terminal
conditional path does not authorize arbitrary conditional comments inside
`begin` or other body statements. Branch ownership, delimiters, value,
evaluation order and count, scope, effects, dispatch, cleanup timing, and
provider identity remain intact. The
[terminal-conditional formatting rules](command-fmt.md#terminal-conditional-comment-ownership)
define the supported owners and destination-validity boundaries. The format
command also defines when the formatter preserves a nested form or a complete file because a directly written expression body has a comment
owned by any grouping delimiter that formatting would remove. The delimiter can wrap the body or group an
operand or call argument within a larger body expression. The formatter owns
comment attachment across sibling expressions: expanding an earlier multiline
handler expression does not consume a trailing comment from a later function-body
expression, call argument, list item, record field, or dictionary entry.
Comments owned by an inner handler delimiter remain with that handler, while a
comment owned by an enclosing call remains outside its arguments. When a final
collection child owns a trailing comment, formatting may move the collection's
closing delimiter to the next line; any following field access or postfix
operator remains attached after that delimiter.

The syntax tree distinguishes an expression body from a block body, retains
whether the form is terminated, and preserves the ordered entries, each
complete handler path and span, argument expressions, block span, and complete
source tokens. Lowering converts a block body to the equivalent `begin` body
and preserves the ordered handler paths, exact handler spans, and arguments.
The AST wire layout serializes that lowered body and entry list. It rejects the
preceding layout header, which encoded only one handler path and argument list.

<!-- source-surface-grammar:start -->
```text
Module        ::= ModuleHeader? UseDecl* Item*
ModuleHeader  ::= "mod" ModuleHeaderPath NL
UseDecl       ::= "use" ModulePath UseAlias? ImportSource? NL
UseAlias      ::= "as" AliasName
AliasName     ::= Identifier
ImportSource  ::= "from" PackageString
ModuleHeaderPath ::= ModuleHeaderSegment ("::" ModuleHeaderSegment)*
ModuleHeaderSegment ::= Name | HoleName
HoleName      ::= "_" identifier-continue+
ModulePath    ::= Name ("::" Name)*
PackageString ::= String
IntLiteral    ::= DecimalLiteral | BinaryLiteral | HexadecimalLiteral
DecimalLiteral ::= ASCII decimal digit+
BinaryLiteral ::= "0b" ("0" | "1")+
HexadecimalLiteral ::= "0x" ASCII hexadecimal digit+
FloatLiteral  ::= DecimalFloatLiteral | HexadecimalFloatLiteral
DecimalFloatLiteral ::= ASCII decimal digit+ ("." ASCII decimal digit+ DecimalExponent? | DecimalExponent)
DecimalExponent ::= ("e" | "E") ("+" | "-")? ASCII decimal digit+
HexadecimalFloatLiteral ::= "0x" HexadecimalSignificand BinaryExponent
HexadecimalSignificand ::= ASCII hexadecimal digit+ ("." ASCII hexadecimal digit*)? | "." ASCII hexadecimal digit+
BinaryExponent ::= ("p" | "P") ("+" | "-")? ASCII decimal digit+
Item          ::= ModuleValueDecl | Function | TestDecl | EffectDecl | HandlerDecl | TypeDecl | SchemaDecl | PublicAlias
ModuleValueDecl ::= "pub"? "let" ModuleBindingName ":" TypeText "=" Expr DeclarationEnd
DeclarationEnd ::= NL | EOF
ModuleBindingName ::= ordinary identifier with ASCII lowercase initial
Function      ::= "pub"? "fn" Name FunctionSignature NL
                  Contract* Body "end" NL?
FunctionSignature ::= "(" ParamList? ")" Return? Effects? CallsiteModifier?
                    | EffectOnlyBinderList "(" ParamList? ")" Return? Effects? CallsiteModifier?
                    | OrdinaryBinderList "(" FixedParamList? ")" Return? Effects?
TestDecl      ::= "test" Name "(" ")" Return Effects? NL
                  Contract* Body "end" NL?
TypeDecl      ::= "pub"? "type" Name TypeParamList? NL TypeVariant* "end" NL?
EffectDecl    ::= "pub"? "effect" Name NL EffectOperation+ "end" NL?
EffectOperation ::= Name "(" EffectParamList? ")" "->" TypeText NL
EffectParamList ::= Name ":" TypeText ("," Name ":" TypeText)*
HandlerDecl   ::= "pub"? "handler" Name "(" ParamList? ")" "for" MemberPath Effects? NL HandlerOperationClause+ "end" NL?
HandlerOperationClause ::= Name "(" HandlerOperationParams? ")" "=>" Expr NL
HandlerOperationParams ::= Name ("," Name)*
SchemaDecl    ::= "pub"? "schema" Name NL SchemaFormat? SchemaField+ SchemaValidation? "end" NL?
SchemaFormat  ::= "format" "binary" NL
SchemaField   ::= Name ":" SchemaFieldType SchemaFieldWhere? NL
SchemaFieldType ::= TypeText | LowercaseSchemaPrimitive | LowercaseReservedBitsPrimitive | ReservedBitsPrimitive | ByteViewPrimitive | RepeatPrimitive | CanonicalRepeatPrimitive | DispatchPrimitive | ExtensionDispatchPrimitive
LowercaseSchemaPrimitive ::= "uint" IntLiteral ("be" | "le")?
LowercaseReservedBitsPrimitive ::= "uint" IntLiteral ("be" | "le")? "reserves" IntLiteral
ReservedBitsPrimitive ::= "ReservedBits" "(" IntLiteral "," IntLiteral ")"
ByteViewPrimitive ::= "ByteView" "(" CountExpr ")"
RepeatPrimitive ::= "Repeat" "(" CountExpr "," SchemaFieldType ")"
CanonicalRepeatPrimitive ::= "[" SchemaFieldType ";" CountExpr "]"
DispatchPrimitive ::= "Dispatch" "(" SchemaFieldReference ("," SchemaFieldReference)? "," DispatchCases ")"
ExtensionDispatchPrimitive ::= "ExtensionDispatch" "(" SchemaFieldReference "," SchemaFieldReference "," DispatchCases ")"
DispatchCases ::= IntLiteral "=>" SchemaFieldType ("," IntLiteral "=>" SchemaFieldType)*
CountExpr ::= IntLiteral | SchemaFieldReference | SchemaFieldReference ("-" | "+" | "*" | "/") SchemaFieldReference
SchemaFieldReference ::= Name ("." Name)*
SchemaFieldWhere ::= "where" (SchemaPredicate | ByteViewMultiplePredicate)
ByteViewMultiplePredicate ::= "payload_count" "multiple" "of" (Name | IntLiteral)
SchemaValidation ::= "validate" SchemaPredicate NL
PublicAlias   ::= "pub" ("fn" | "type" | "schema") Name "=" MemberPath NL
TypeParamList ::= "<" Name ("," Name)* ","? ">"
TypeText      ::= VariantRefinementType | NamedType | UnitType | RecordType | FunctionType
NamedType     ::= TypePath NamedTypeArguments?
UnitType      ::= "(" ")"
RecordType    ::= "{" RecordTypeFields? "}"
RecordTypeFields ::= RecordTypeField ("," RecordTypeField)* ","?
RecordTypeField ::= FieldName ":" TypeText
FieldName      ::= Name | "effect"
FunctionType  ::= "fn" "(" FunctionTypeParams? ")" "->" TypeText Effects?
FunctionTypeParams ::= FunctionTypeParam ("," FunctionTypeParam)* ","?
FunctionTypeParam ::= Name ":" TypeText | TypeText | "..." TypeText?
VariantRefinementType ::= VariantAlternative ("|" VariantAlternative)*
VariantAlternative ::= NamedAdtBase "::" UpperName | TypePath RefinementTypeArguments "::" UpperName
NamedAdtBase  ::= (Name "::")* UpperName
NamedTypeArguments ::= "<" TypeText ("," TypeText)* ","? ">"
RefinementTypeArguments ::= "<" TypeText ("," TypeText)* ">"
TypePath      ::= Name ("::" Name)*
OrdinaryBinderList ::= "<" TypeBinder ("," TypeBinder)* ("," EffectBinder)? ","? ">"
EffectOnlyBinderList ::= "<" EffectBinder ","? ">"
TypeBinder    ::= ordinary identifier
EffectBinder  ::= "effect" Name
TypeVariant   ::= "pub"? UpperName TypeVariantFields? NL
TypeVariantFields ::= "(" TypeVariantField ("," TypeVariantField)* ","? ")"
                  | "{" TypeVariantField ("," TypeVariantField)* ","? "}"
TypeVariantField ::= Name ":" TypeText | TypeText
ParamList     ::= Param ("," Param)* ","?
Param         ::= Name (":" (VariadicMarker TypeText? | TypeText))?
FixedParamList ::= FixedParam ("," FixedParam)* ","?
FixedParam    ::= Name (":" TypeText)?
VariadicMarker ::= "..."
Return        ::= "->" ResultBinding? TypeText
ResultBinding ::= Name ":"
Effects       ::= "effects" "[" EffectList? "]"
CallsiteModifier ::= "callsite"
EffectList    ::= EffectEntry ("," EffectEntry)* ","?
EffectEntry   ::= MemberPath | "..." Name
Contract      ::= ("require" | "ensure" | "invariant") FunctionContractPredicate NL
FunctionContractPredicate ::= FunctionContractPredicatePrefix (FunctionContractPredicateOp FunctionContractPredicatePrefix)*
FunctionContractPredicateOp ::= SchemaPredicateOp | "%"
FunctionContractPredicatePrefix ::= ("not" | "-" | "~") FunctionContractPredicatePrefix | FunctionContractPredicatePostfix
FunctionContractPredicatePostfix ::= FunctionContractPredicatePrimary (FunctionContractPredicateCall | FieldAccess)*
FunctionContractPredicatePrimary ::= Literal | NamePath | "perform" MemberPath "::" Name FunctionContractPredicateCall | "(" FunctionContractPredicate ")" | "()"
FunctionContractPredicateCall ::= "(" FunctionContractPredicate ("," FunctionContractPredicate)* ","? ")" | "(" ")"
SatisfyPredicate ::= SatisfyPredicatePrefix (SatisfyPredicateOp SatisfyPredicatePrefix)*
SatisfyPredicateOp ::= SchemaPredicateOp | "%"
SatisfyPredicatePrefix ::= ("not" | "-" | "~") SatisfyPredicatePrefix | SatisfyPredicatePostfix
SatisfyPredicatePostfix ::= SatisfyPredicatePrimary (SatisfyPredicateCall | FieldAccess)*
SatisfyPredicatePrimary ::= Literal | NamePath | "perform" MemberPath "::" Name SatisfyPredicateCall | "(" SatisfyPredicate ")" | "()"
SatisfyPredicateCall ::= "(" SatisfyPredicate ("," SatisfyPredicate)* ","? ")" | "(" ")"
SchemaPredicate ::= SchemaPredicatePrefix (SchemaPredicateOp SchemaPredicatePrefix)*
SchemaPredicateOp ::= "or" | "and" | "|" | "^" | "&" | "==" | "!="
                  | "<" | "<=" | ">" | ">=" | "<<" | ">>" | ">>>"
                  | "+" | "-" | "*" | "/"
SchemaPredicatePrefix ::= ("not" | "-" | "~") SchemaPredicatePrefix | SchemaPredicatePostfix
SchemaPredicatePostfix ::= SchemaPredicatePrimary (SchemaPredicateCall | FieldAccess)*
SchemaPredicatePrimary ::= Literal | NamePath | "perform" MemberPath "::" Name SchemaPredicateCall | "(" SchemaPredicate ")" | "()"
SchemaPredicateCall ::= "(" SchemaPredicate ("," SchemaPredicate)* ","? ")" | "(" ")"
Body          ::= (LetLine | DeferStatement | ExprLine)*
LetLine       ::= "let" LetPattern (":" TypeText)? "=" Expr NL
DeferStatement ::= "defer" Expr NL | "defer" NL Body "end" NL?
LetPattern    ::= "_" | BindingName | ConstructorPattern | RecordPattern
ExprLine      ::= Expr NL
Expr          ::= PrefixExpr (BinaryOp PrefixExpr)*
BinaryOp      ::= "|>" | "or" | "and" | "|" | "^" | "&" | "==" | "!="
                  | "<" | "<=" | ">" | ">=" | "<<" | ">>" | ">>>"
                  | "+" | "-" | "*" | "/" | "%"
PrefixExpr    ::= ("not" | "-" | "~") PrefixExpr | PostfixExpr
PostfixExpr   ::= PrimaryExpr (Call | TypeArgs | FieldAccess | "?")*
PrimaryExpr   ::= Hole | Literal | NamePath | Perform | Handle | SchemaDecode | SchemaEncode | SchemaValidate | BeginExpr | "(" Expr ")" | "()"
                  | Record | Dict | List | Match | If
Hole          ::= ("_" | HoleName) SatisfyClause?
SatisfyClause ::= "satisfy" Name "=>" SatisfyPredicate
BeginExpr     ::= "begin" NL CleanupBody "end"
CleanupBody   ::= (CleanupLetLine | CleanupDefer | CleanupExprLine)*
CleanupLetLine ::= "let" LetPattern (":" TypeText)? "=" CleanupExprLine
CleanupDefer  ::= "defer" Expr CleanupLineEnd | "defer" NL CleanupBody "end" NL?
CleanupExprLine ::= Expr CleanupLineEnd
CleanupLineEnd ::= NL | lookahead("end")
SchemaDecode  ::= "decode" MemberPath "from" Expr "at" Expr
SchemaEncode  ::= "encode" MemberPath "from" Expr
SchemaValidate ::= "validate" MemberPath "from" Expr "at" Expr
Perform       ::= "perform" MemberPath "::" Name "(" ArgList? ")"
Handle        ::= SingleHandle | ExpressionHandle | BlockHandle
SingleHandle  ::= "handle" Expr DelimitedNL* "with" HandlerApplication
DelimitedNL   ::= NL while a grouping delimiter is open and no expression block is open
ExpressionHandle ::= "handle" Expr DelimitedNL* "with" NL+ HandlerEntries "end"
BlockHandle   ::= "handle" NL+ Body "with" NL+ HandlerEntries "end"
HandlerApplication ::= MemberPath DelimitedNL* "(" ArgList? ")"
HandlerEntries ::= HandlerApplication ("," NL+ HandlerApplication)* ","? NL+
Call          ::= "(" ArgList? ")"
ArgList       ::= Expr ("," Expr)* ","?
TypeArgs      ::= "<" TypeText ("," TypeText)* ","? ">"
FieldAccess   ::= "." Name
Record        ::= "{" (Name ":" Expr) ("," Name ":" Expr)* ","? "}"
Dict          ::= "{" Expr ":" Expr ("," Expr ":" Expr)* ","? "}"
List          ::= "[" ArgList? "]"
Match         ::= "match" Expr NL MatchArm+ "end"
MatchArm      ::= Pattern "=>" Expr NL+
If            ::= "if" Expr NL BranchBody ElseIf* Else? "end"
ElseIf        ::= "else" "if" Expr NL BranchBody
Else          ::= "else" NL BranchBody
BranchBody    ::= BranchLine+
BranchLine    ::= "let" LetPattern (":" TypeText)? "=" Expr BranchLineEnd | "defer" Expr BranchLineEnd | "defer" NL CleanupBody "end" NL? | Expr BranchLineEnd
BranchLineEnd ::= NL | lookahead("else") | lookahead("end")
Pattern       ::= "_" | BindingName | Literal | ConstructorPattern | RecordPattern
ConstructorPattern ::= ConstructorName "(" PatternList? ")" | ConstructorName
ConstructorName ::= UpperName | Name "::" Name ("::" Name)*
RecordPattern ::= "{" PatternFieldList? "}"
PatternList   ::= Pattern ("," Pattern)* ","?
PatternFieldList ::= PatternField ("," PatternField)* ","?
PatternField  ::= Name ":" Pattern
MemberPath    ::= Name ("::" Name)*
```
<!-- source-surface-grammar:end -->

## References

- Grammar artifact: [source-surface-executable.pl](source-surface-executable.pl).
- Parser: `crates/veln-syntax/src/parser/` and `crates/veln-syntax/src/lexer.rs`.
- Formatter and recovered-import preservation:
  `crates/veln-syntax/src/format/declarations.rs` and
  `crates/veln-syntax/src/tests/import_aliases.rs`.
- Source identity and companion visibility: `crates/veln-analysis/src/surface/`.
- Handler newline boundaries: the accepted
  [direct-defer case](source-surface-fixtures/accepted/short-handler-direct-defer-grouped-line-break.veln)
  and the rejected
  [open-expression-block case](source-surface-fixtures/rejected/short-handler-after-defer-group-line-break.veln)
  corroborate whether a grouping-delimited newline can continue to `with`.

## Read by task

- Updating parser behavior, AST source shape, source metadata, declaration
  rules, or formatter output.
- Checking whether a syntax feature is implemented rather than proposed.
- Aligning examples, diagnostics, or command behavior with accepted source
  syntax.

## Skip unless needed

- Do not read proposal or phase history before this page.
- Use [source-decisions.md](source-decisions.md) only when rationale is needed
  after the implemented source behavior is clear.
