---
role: specification
authority: normative
specification-coverage: usage=#lsp-encoding; behavior=#lsp-navigation-formatting-and-rename; limits=#boundaries
update-when: The `veln lsp` semantic-token, publish-diagnostic, hover, completion, signature-help, navigation, formatting, rename, virtual-document, VSCode integration, executable LSP evidence, or shared LSP/MCP presentation or navigation declaration policy changes.
---

# Editor Support

This page specifies implemented editor-facing classification and interaction.
It covers compiler-owned editor records, LSP diagnostics, navigation, hover,
completion, signature help, formatting, rename, semantic-token transport, and
VSCode integration.

## Read First

- Source lexical tokens come from `veln-syntax`.
- Editor-neutral semantic records come from `veln-editor`.
- LSP `textDocument/semanticTokens/full` integer data comes from `veln-lsp`.
- LSP `textDocument/publishDiagnostics` messages come from `veln-lsp`.
- Definition and reference identity comes from `veln-language-service`.
- Hover, completion, and signature help come from `veln-language-service`.
- LSP `textDocument/definition`, `textDocument/references`,
  `textDocument/prepareRename`, and `textDocument/rename` convert shared
  navigation results to LSP responses in `veln-lsp`.
- LSP `veln/virtualDocument` reads immutable direct path, vendor, mirror,
  locally available direct git, and embedded standard-library source from
  retained package snapshots in `veln-lsp`.
- LSP `textDocument/formatting` is implemented in `veln-lsp`.
- The stdio LSP server starts through `veln lsp`.
- TextMate fallback highlighting is contributed by
  `editors/vscode/syntaxes/veln.tmLanguage.json`.
- VSCode starts the language server when a `.veln` document opens and requests
  full-document semantic tokens. It enables workspace diagnostics for Veln
  project folders. It also registers definition and `veln-pkg` virtual-document
  providers.

## Semantic Token Records

`veln-editor` returns Veln-owned records with a source span, token type, and
modifier bitset. These records are independent of LSP integer encoding so tests
can assert classifications without starting an editor.

The collector is error tolerant because it works from the lossless lexical token
stream. Parse or semantic diagnostics do not prevent lexical fallback tokens or
safe semantic classifications from being returned.

## Token Classes

The implemented semantic token types are standard LSP token types:

| Veln source element | LSP token type | Modifiers |
| --- | --- | --- |
| module name segment | `namespace` | `declaration` |
| use alias segment | `namespace` | `declaration` |
| function declaration name | `function` | `declaration` |
| function call or known function reference | `function` | none |
| `callsite` declaration modifier | `keyword` | none |
| built-in `callsite` body reference | `variable` | `readonly` |
| test declaration name | `function` | `declaration`, `test` |
| schema declaration name | `type` | `declaration` |
| parameter declaration | `parameter` | `declaration`, `readonly` |
| parameter reference | `parameter` | `readonly` |
| let binding declaration | `variable` | `declaration`, `readonly` |
| local binding reference | `variable` | `readonly` |
| result binding | `variable` | `declaration`, `readonly`, `result` |
| handler operation clause binding | `parameter` | `declaration`, `readonly` |
| handler operation clause binding reference | `parameter` | `readonly` |
| type name | `type` | none |
| variant-refinement base path segment | `type` | none |
| variant-refinement final variant segment | `enumMember` | none |
| variant-refinement union separator (`|`) | `operator` | none |
| effect label | `enumMember` | none |
| schema format name | `enumMember` | none |
| record or field-access field | `property` | none |
| unnamed or named hole | `variable` | `hole` |
| prelude function | `function` | `defaultLibrary` |

Lexical fallback also classifies `#` comments, strings, numbers, keywords, and
operators with the matching standard LSP token types. Decimal, lowercase `0b`
binary, and lowercase `0x` hexadecimal integer literals are each one `number`
token. Dotted-decimal, decimal-exponent, and hexadecimal-exponent Float
literals are each one `number` token. A malformed exponent candidate remains
one numeric candidate so diagnostics and editor ranges do not expose a valid
prefix followed by an unrelated suffix. The remainder token `%`
is an `operator` without modifiers in semantic
fallback and in the VSCode TextMate grammar. The contextual `satisfy` marker
and boolean literals are highlighted as keywords. `begin` and `defer` are
keyword tokens in the lexical fallback and the VSCode grammar. This applies
to both `defer Expr` and block forms. A short `defer` does not open an additional
`end`-delimited body: the following handler operation clause retains its own
heading and parameter classifications. A handler
declaration classifies its `for` separator as a keyword. `handles` is an
ordinary identifier in both semantic-token fallback and the VSCode grammar.

In a complete `validate Schema from value at offset` expression, `validate`,
`from`, and `at` are `keyword` tokens. The schema path keeps its ordinary
`type` classification. Names and variant-refinement type arguments inside both
operand expressions keep their ordinary semantic classifications. Outside
this expression form, a binding or reference named `validate` keeps the token
class for that binding or reference instead of becoming a keyword.

The only Veln-specific semantic token modifiers are `test`, `result`, and
`hole`.

Singleton and union variant-refinement annotations use these classifications
in parameters, results, ADT, record, and schema fields, handler and effect
signatures, local annotations, and explicit expression type arguments. Every written
segment of a qualified or alias-qualified base is a `type` token. The final
variant is an `enumMember` token. These annotation occurrences are references,
not synthetic declarations, so they do not receive the `declaration` modifier.
Nested refinements follow the same rules.
If an unrelated single-line or continued structure exceeds the presentation
parse-structure limit, the collector does not withhold variant-refinement
classes from the full document. Variant refinements in bounded structures
before and after the over-limit structure keep these token classes, modifiers,
and source ranges. An `else if` continuation belongs to its enclosing `if`
structure for this boundary; its final `end` restores the surrounding
top-level boundary. A constructor expression remains distinct from a
refinement variant at this boundary.

In an ordinary function, a binding named `callsite` uses the same parameter,
result, local, or pattern token class and modifiers as any other binding. It is
not presented as the built-in local or as a same-named function unless the
occurrence is a function call target. The built-in local applies only when the
enclosing source function has the declaration modifier.

## LSP Encoding

`veln-lsp` exposes the semantic-token legend, full-token response data, and a
stdio JSON-RPC server. The server advertises `textDocumentSync`,
`definitionProvider`, `referencesProvider`, `documentFormattingProvider`,
`hoverProvider`, `completionProvider` with `:` as a trigger character,
`signatureHelpProvider`, `renameProvider.prepareProvider`, and
`semanticTokensProvider` with full-document semantic token support. It
handles `initialize`, `initialized`,
`shutdown`, `exit`, `textDocument/didOpen`, `textDocument/didChange`,
`textDocument/didClose`, `textDocument/semanticTokens/full`,
`textDocument/definition`, `textDocument/references`,
`textDocument/hover`, `textDocument/completion`, `textDocument/signatureHelp`,
`textDocument/formatting`, `textDocument/prepareRename`, and `textDocument/rename`.

The full response uses LSP relative integer encoding in groups of five:

1. delta line
2. delta start character
3. token length
4. token type index
5. token modifier bitset

Tokens are sorted before encoding. Overlapping ranges are skipped so the encoded
stream remains valid for LSP clients.
Start characters and token lengths count UTF-16 code units, including when a
non-BMP scalar precedes a token on the same line.

## LSP Hover, Completion, And Signature Help

`textDocument/hover` returns source presentation for a valid explicit import
alias declaration, an alias qualifier, or a function, type, type alias, or
constructor selected through that qualifier. The plaintext content preserves
the written local qualifier and reports its package provenance and target
module. Workspace provenance is
reported as `workspace`; a direct dependency uses its package identity. An
alias hover labels the import alias. A member hover labels the existing member
kind and its alias-qualified spelling. Other valid positions return `null`.

`textDocument/completion` returns a completion-item array. Each call-site
declaration-modifier item has `label` set to `callsite`, completion-item `kind`
14, and `detail` set to `call-site declaration modifier`. Each built-in
call-site local item has the same label, completion-item `kind` 6, and `detail`
set to `built-in SourceLocation local`. A valid retained-source position with
no completion candidate returns an empty array. Immediately after a valid
explicit import alias and `::`, completion returns the public navigable
members of the target module. The item label is the member name. Its kind uses
the corresponding LSP function, type, or constructor kind, and its detail
preserves the written qualifier, package
provenance, and target module. Items sort by label and declaration kind.

`textDocument/signatureHelp` returns one signature for the resolved source
function call. The result has `activeSignature` 0, the zero-based active
parameter index, the complete function signature as the signature label, and
one parameter entry per declared parameter. Each parameter entry labels the
parameter with its name and type. Generic ADT names and function types keep
their ordinary source presentation in both label forms. Inferred source-ADT
parameter classifications and function input or result variance do not add
modifiers or replace a written type name. A valid retained-source position
that does not resolve to a supported source function call returns `null`.
Bare ordinary calls and qualified source-function calls are supported. A
qualified function named `handle` resolves as a call target, while the bare
`handle (expression) with handler()` operator returns `null` at its grouping
parenthesis.

Hover, completion, and signature-help requests use the retained project snapshot and
the same position shape, UTF-16 conversion, invalid-position response, and
failure-state preservation specified for navigation below.

## LSP Diagnostics

The stdio server resolves each folder in `initialize.workspaceFolders` to its
filesystem identity before it selects package roots. A folder with a regular
`veln.toml` becomes one workspace project, and selection does not continue
below it. Otherwise, the first manifest package on each directory branch
becomes a workspace project. If no branch contains a manifest, the resolved
folder becomes one anonymous workspace project. The selected filesystem
identities are sorted and deduplicated.
When a workspace folder is supplied through a directory symbolic link, the
deduplicated project uses the resolved filesystem identity for project
selection while document requests and published locations remain valid for the
client-supplied path.

Nested manifest discovery does not follow directory symbolic links. It skips
`.git` and treats `target` as an ordinary directory. Explicit outer and nested
workspace folders remain separate workspace projects. Analysis can load a
source dependency without adding that dependency as a workspace project; the
client must supply the dependency as a workspace folder to initialize it as a
workspace project. Package-root selection finishes before source discovery or
analysis starts.

When no workspace folders are present, the server applies the same selection
rules to `initialize.rootUri`. When the client sends no workspace identity, the
server leaves workspace roots empty and publishes document-scoped diagnostics
for open documents only.

For files inside a resolved workspace root, the server discovers project
`.veln` files the same way `check` and `run` do. For each resolved root, a
descendant regular `veln.toml` excludes that nested package's saved sources,
while an ordinary `target` directory remains discoverable. The server excludes
doctest-generated sources, overlays open unsaved editor text onto the
discovered source set, and includes open new `.veln` buffers that do not exist
on disk yet. It publishes
`textDocument/publishDiagnostics` for every discovered or open workspace source
file, including unopened files. It also publishes empty diagnostic lists for
previously reported files that become clean or leave discovery.

For documents outside resolved workspace roots, diagnostics remain
document-scoped and are computed from the in-editor document text. Parse
diagnostics are reported first. This includes
`parse.variant_refinement_type` for malformed variant-refinement-shaped type
text; its LSP range is the parser's incomplete or misplaced source span. It
also includes `parse.float_literal` for malformed or range-invalid decimal and
hexadecimal Float literals; the LSP range covers the complete candidate, and
that parse failure produces no formatting edits. When
parsing succeeds, the server lowers the document into the surface module model
and publishes semantic diagnostics from the checked surface module. Parse-clean
source invalid-name records are passed to that checked surface model, so
document-scoped diagnostics include the implemented source identifier casing
failures specified by [names-effects.md](names-effects.md).
For workspace sources, saved snapshots and open-document overlays publish
source identifier casing diagnostics for the selected workspace project only,
including source-path-derived module segment diagnostics at the zero-width
source-start range specified by [name-resolution.md](name-resolution.md).
Workspace project analysis and document-scoped analysis both check parse-clean
module immutable value declarations using the finite-data initializer,
annotation-visibility, imported-lookup, package-identity, and selected
same-module or imported dependency rules across package sources. They publish
any resulting semantic diagnostics. Workspace language-service navigation
exposes accepted declarations and references through definition, references,
prepare-rename, and rename as specified below. Completion and signature help do
not expose module values.

When a workspace source has an invalid source-path-derived module identity,
the language service does not expose that source or its declarations as normal
workspace navigation candidates. Definition, references, prepare-rename, and
rename return no selected symbol or edits for positions in that source and for
qualified selections that would resolve through that invalid module identity.
References and rename edits for valid symbols selected from other sources do
not include occurrences inside that invalid source.
Navigation for unrelated valid workspace sources remains available.
Invalid source declarations, function parameters, result bindings, local and
pattern bindings, satisfy candidate bindings, handler context parameters, and
handler operation-clause parameters do not enter the normal LSP navigation
symbol set. Definition, references, and prepare-rename expose only the recovery
navigation records specified below. Rename requests for a recovery record use
the selected recovery record's retained declaration and linked in-scope
references. Invalid casing in an unselected package root does not produce a
workspace diagnostic for the selected project.

Published diagnostics use standard LSP severity numbers and zero-based ranges.
The diagnostic `message` preserves the compiler diagnostic message, the
diagnostic `code` is the Veln diagnostic id, and the diagnostic `source` is
`veln`. Primary diagnostic ranges are half-open. The server converts their
one-based Unicode-scalar source positions to zero-based UTF-16 positions from
the effective source text. A non-BMP scalar before a position therefore adds
two UTF-16 code units to the LSP character offset. Workspace publication uses
the same conversion as document publication and includes unsaved overlays in
that effective text.

Each compiler related note becomes an LSP `relatedInformation` entry when it
has a text message, a source available to the current document or workspace
diagnostic publication, and a source span whose start and end each contain
one-based line and Unicode-scalar column fields plus a zero-based byte offset.
Each position must identify the same UTF-8 scalar boundary in the available
source through all three fields, and the start byte offset must not follow the
end byte offset. Entries retain compiler diagnostic order. Each location uses
that source's URI and the same half-open UTF-16 range conversion as the primary
diagnostic. Notes with missing or malformed required fields, unavailable
sources, out-of-source or inconsistent positions, or reversed ranges remain
available only through the compiler diagnostic envelope.

This projection applies to variant-refinement diagnostics, including
`type.variant_union_base`. For `type.variant_refinement_unknown`, the primary
range selects the failed final segment. A source-backed resolved ADT and its
visible variants become related-information entries in compiler order. A
source-less entry without a declaration span remains available only through
the compiler diagnostic envelope. Diagnostic projection alone does not
establish a navigation identity; the shared navigation rules below separately
define the eligible workspace-base identity retained for an invalid final
segment. The checked stdio evidence is under
`examples/specification/lsp/adt-variant-refinement-diagnostics/`.

Span-less diagnostics are published at a zero-width start range while
preserving the compiler-owned diagnostic id, including
`toolchain.invalid_symbol_case`. Source-path-derived module segment
diagnostics include LSP `data` with the observable source-path origin
projection: `origin`, `occurrence`, `source_path`, `source_kind`, `segment`,
and `segment_index`. The remaining diagnostic detail contract is the shared
compiler diagnostic contract routed by [diagnostics-json.md](diagnostics-json.md).

## LSP Navigation, Formatting, And Rename

`veln-language-service` accepts an effective project snapshot and a one-based
Unicode-scalar source position. It returns the selected symbol, its definition,
and deterministic reference locations as Veln source identities and ranges.
The result contains no URI serialization, JSON, JSON-RPC, or LSP coordinate
representation.

`veln-lsp` captures the workspace manifest, saved workspace sources, valid
direct path, vendor, mirror, and locally available direct git dependency
snapshots, and the embedded standard-package snapshot together for each
selected workspace project. A git `subdir` selects the package root below the
available repository tree. The LSP server does not clone, fetch, or check out a
git dependency. It constructs the standard snapshot directly from the
embedded manifest and distribution sources without materializing a filesystem
tree. Navigation starts from that retained project snapshot. The server
applies open-document overlays to workspace sources before calling the shared
language service. It converts shared locations to LSP URIs and zero-based
ranges.
Definition and references use the shared selected symbol and reference set.
Prepare-rename and rename use the same selected-symbol model only for
rename-supported symbol classes.

### Explicit import alias navigation

A valid explicit import alias is a module-local import-namespace identity.
It is distinct from the imported module and from every declaration reached
through that module. Selection at the alias declaration or at the first
qualifier segment of an alias-qualified path selects the alias. Definition
returns the alias token in the `use` declaration. References contain only
qualifier occurrences in sources with the same module identity. Rename edits
the declaration and those qualifiers. It does not edit the written import
target, qualified member leaves, or a same-spelled alias owned by another
module. A unique or ambiguous exact written import path takes precedence over
a same-spelled alias. The path's module segments do not select, reference, or
rename that alias. A unique exact path can still select its target member. An
ambiguous exact path selects no navigation identity at any module or member
segment and does not fall back to a same-spelled alias, including when that
alias's module has a matching function, type, or constructor. The contextual
identifier spellings `callsite`, `handler`, and `handle` keep this alias
identity at both their declarations and qualifier occurrences.

Exact-path precedence is specific to the complete qualifier path being
selected. Given `use alpha as foo` and `use foo::bar`, `foo::value` still
selects the alias and a member from `alpha`, while `foo::bar::value` selects
the exact-path member. Reversing those occurrences in a source does not change
either selection.

Selection at an alias-qualified member leaf keeps the member's existing
function, type, type alias, constructor, or module-value identity. Member
references and rename include alias-qualified member leaves, but exclude the
alias declaration, qualifier tokens, and written import target. This behavior
does not add navigation for a new member declaration class.

Hover for functions, types, type aliases, and constructors and qualified
completion use the same valid alias identity and target provenance as
navigation. A same-spelled alias in another importing module
therefore retains its own target. Invalid-cased, colliding, and
syntax-recovered aliases produce neither alias-qualified hover nor qualified
completion. Completion exposes only existing public declaration kinds that
are navigable in the resolved target module; it does not make private or new
declaration classes visible.

An invalid-cased, reserved, colliding, duplicate-target, or syntax-recovered
alias creates no normal alias navigation identity. An alias replacement must
start with an ASCII lowercase letter. The name `prelude` returns
`rename.reserved`, and a collision in the owning module's import namespace
returns `rename.conflict`. The namespace includes every exact spelling
accepted by [import resolution](name-resolution.md#explicit-import-aliases),
including the selected alias declaration's own written target path. A conflict
with that target reports its final path segment as the conflicting declaration.
A syntax-recovered import does not participate in that namespace and cannot
block a valid rename. An unrelated parse error in the same source does not
remove a parse-clean alias declaration, its qualifier references, or the
target-member identity reached through those qualifiers. Both rename failures
produce no edits. The unrelated parse error also does not restore an
invalid-cased alias declaration or qualifier as a normal or recovery navigation
identity.

Sources with one module identity may be supplied in any order. Alias
selection, definition, reference sets, and rename edit sets stay unchanged.
Conflict details and ordered locations use stable source-path and token order.
LSP definition,
references, prepare-rename, and rename project the shared result with their
ordinary UTF-16 coordinate conversion. The checked
[`explicit-import-alias-navigation`](../../examples/specification/lsp/explicit-import-alias-navigation/)
case covers alias and target-member navigation, alias and member hover,
workspace and dependency provenance in qualified completion, exact-path
precedence,
mixed alias-qualified and exact paths with the same first segment,
ambiguous exact-path qualifier and member blocking without alias fallback,
navigation beside an unrelated parse error, presentation exclusion for
colliding, invalid-cased, and syntax-recovered aliases, invalid-alias
navigation exclusion with and without an unrelated parse error,
recovered-import rename, conflicts with
another import and with the selected alias's own target path, stable conflict
details, and edit-free rejection. Shared-language-service tests cover the
ambiguous function, type, and constructor member boundary and complete rename
edit sets in the original and reversed combined-source order.

### Module immutable-value navigation

A typed module `let` declaration has one package-aware value identity. Direct
references in its declaring module, qualified references through an imported
module, and references through an explicit import alias select that same
identity. Definition returns the declaration name. References return only
workspace occurrences resolved to that identity. Equal initializer data and a
same-spelled function or module value do not join the reference set.

For a workspace declaration, prepare-rename returns the selected declaration
or reference range. Rename edits the declaration and every workspace reference
in that identity's reference set. The replacement must start with an ASCII
lowercase letter. The qualifier portion of an alias-qualified reference keeps
the separate import-alias identity described above.

Module values and functions share one module rename namespace. A replacement
that duplicates either declaration kind in the selected module returns
`rename.conflict` with no edits. The inverse function-to-module-value collision
has the same outcome. A module-value rename also returns that failure when an
edited bare reference would bind to a function-local or handler-clause binding
with the replacement name. Qualified references cannot be captured by those
lexical bindings. When a qualified module-value leaf has the same spelling as
a parameter or local binding, definition, references, and rename select the
module value. A bare occurrence keeps the lexical binding identity.

For a public module value, rename conflict prediction checks every workspace
module that receives its bare exports. An edited bare reference cannot be
captured by a top-level function or module value in the consumer module. A
second imported public function or module value with the replacement name
cannot make an edited reference or an existing unedited reference ambiguous.
This check includes public bare exports from retained direct dependencies and
exported standard-library sources. A package candidate must match the package
and module owner resolved for the import; a same-named module in another
package does not conflict. A standard-library conflict location uses the
retained declaration's immutable `veln-pkg:` URI.
Either outcome returns `rename.conflict` with the consumer module as the
affected scope and no edits. An explicit import alias grants qualified access
only and does not make the selected value visible for this bare-name check.
In the selected declaration's own module, the renamed local declaration takes
precedence over a same-named bare import. The import does not cause a consumer
ambiguity failure there, but another local module value or function still
causes a shared-namespace conflict.

An explicit function result binding shadows a same-named module value only in
the function's `ensure` clauses. A same-named occurrence in the function body
continues to select the module value, so definition, references, and rename use
the module-value identity for that occurrence.

Public module values from retained direct dependencies participate in
definition and workspace references by their package and module owner. Values
with the same module and declaration name in different packages remain
distinct. Their definitions use immutable `veln-pkg:` locations, so
prepare-rename returns no range and rename returns no edits for a package
selection. A package-owned declaration or reference cannot select a workspace
occurrence merely because its source path and range are equal. An unresolved
workspace occurrence at that colliding path and range therefore returns no
definition, references, prepare-rename range, or rename edits. A public module
value in an exported standard-library source participates in definition through
its direct, qualified, or explicit-alias import selection. Its definition uses
the immutable `veln-pkg:` location for that retained standard-library source.
Standard-library module values do not participate in references or rename.
Hover, completion, and signature help do not expose module values, including an
alias-qualified module-value leaf.

The checked
[`module-value-navigation`](../../examples/specification/lsp/module-value-navigation/)
case covers definition, declaration-inclusive references, prepare-rename, and
rename across direct, qualified, and aliased workspace references, and checks
that alias-qualified module-value hover returns `null`. Focused
semantic-navigation, language-service, and LSP tests cover equal initializer
data, same-spelled functions, package-distinct dependency identities,
standard-library definition with empty references, standard-library bare-export
rename conflicts, shared-namespace rename conflicts, lexical capture rejection,
and edit-free conflict responses. The executable
LSP case also checks consumer-module capture and ambiguity caused by an
unedited reference to the requested name.
The checked
[`module-value-navigation-boundaries`](../../examples/specification/lsp/module-value-navigation-boundaries/)
case covers qualified leaves beside same-named lexical bindings, package-owned
bare-export conflicts, edit-free rejection, and owner-module import
precedence. The checked
[`module-value-package-occurrence-provenance`](../../examples/specification/lsp/module-value-package-occurrence-provenance/)
case covers the colliding workspace path-and-range boundary while retaining
definition and reference results for the valid package selection.

### Shared variant-refinement navigation

For a valid singleton or union variant-refinement annotation, the written base
and final variant remain separate navigation identities. A direct base segment
selects its ADT declaration. A base segment that resolves through a visible,
finite, acyclic alias chain selects the written public type-alias declaration.
Each alias target resolves in the alias declaration's type namespace, so a
workspace alias can target a dependency ADT and a retained dependency or
standard-library alias can target an ADT from its own package. A bare target
in a retained package alias selects a same-module type or alias first. If that
module has no matching declaration, one public implicit `std::prelude` type or
alias with that spelling is eligible. Multiple matching prelude declarations
leave the target unresolved. A qualified target has no implicit-prelude
fallback. The final variant segment selects the visible constructor of the
resolved target ADT.
When the same qualified module and type spelling is reachable through imports
from multiple packages, the base is ambiguous. The direct base, an alias chain
that depends on it, and their final variants expose no navigation identity,
regardless of import order.
The complete refinement must resolve before the final constructor segment is
selectable. If the written generic-argument count differs from the resolved
terminal ADT's declared parameter count, or any generic argument contains an
unresolved named type or invalid nested refinement, no segment is selectable.
Generic arguments resolve recursively; a type parameter declared by the
enclosing ADT is resolved in that ADT's payload annotation. A union is also
invalid when its alternatives resolve to different terminal ADT identities or
different canonical generic arguments; none of that union's base or variant
segments has a shared identity. Resolving one alternative independently does
not make that invalid refinement a type, alias, or constructor occurrence.
Canonical generic-argument comparison uses resolved type identities rather
than written spellings. A transparent alias and its target therefore compare
equal. In an enclosing generic ADT, two arguments compare equal only when they
refer to the same declared type-parameter position. These rules also apply
when the refinement base resolves through a retained dependency or
standard-library alias.

When a syntactically complete final segment is unknown, names a non-constructor,
or names a constructor owned by another ADT, the shared service retains a base
identity only for a written workspace ADT or workspace type alias. A workspace
alias may terminate at a dependency or standard-library ADT. Every union
alternative must have the same terminal ADT and canonical generic arguments.
The service exposes no constructor identity for any final segment in such an
invalid union. An inaccessible or non-unique same-owner constructor blocks
recovery.

| Written base | Definition | References | Prepare-rename | Rename |
| --- | --- | --- | --- | --- |
| Workspace ADT | Workspace declaration | Declaration and workspace occurrences | Selected base | Declaration and workspace occurrences |
| Workspace alias | Workspace alias declaration | Alias declaration and workspace occurrences | Selected base | Alias declaration and workspace occurrences |
| Dependency, standard-library, package-backed, or source-less declaration | Empty | Empty | Empty | Empty |

The index classifies each invalid union group once and reuses that result for
selection and reference collection. Prepare-rename and rename consume the same
selection and reference set. Deterministic adjacent-width measurements cover
direct and alias-qualified unknown and wrong-owner finals.
An exact `.test.veln` companion can select a private workspace ADT and its
private constructor through a qualified refinement when it explicitly imports
the target module. Shared selection and references then use the private
declarations' ordinary workspace identities. Another test module, including
one with the same qualified spelling, receives no shared identity for those
private refinement segments.
Its eligible references include constructor expressions, constructor patterns,
and every direct or alias-qualified refinement occurrence for that constructor.
A same-spelled variant owned by another ADT is not in the set.

Rename selection on a refinement variant uses that constructor identity and
its linked occurrences. The base alias is not part of the constructor identity.
Rename selection on the alias base uses the alias declaration and its written
base occurrences without selecting the target ADT or constructor.
Navigation-index construction remains bounded as valid refinement occurrence
count, alias-chain depth, union width, generic parameter count, or nesting depth
grows. The checked workloads use deterministic work and retained-size measures;
elapsed time is diagnostic and does not define a conformance threshold.
A retained direct-dependency or standard-library type alias used as the base
of a valid refinement is a narrow exception to the ordinary package-alias
definition policy below. When the refinement resolves through a visible,
finite, acyclic alias chain to the selected ADT and constructor, definition on
the base returns the written public type-alias declaration. Its final variant
uses the resolved package constructor identity for definition and references.

### LSP variant-refinement projection

Completion, signature-help, and navigation requests convert zero-based UTF-16
LSP characters to shared one-based Unicode-scalar positions. Navigation
responses convert shared ranges back to zero-based UTF-16 LSP ranges using the
retained source snapshot.
Definition and references project the shared selection and reference set.
`includeDeclaration` determines whether references add the selected declaration.
Prepare-rename projects the shared selection range. Rename applies the existing
constructor or alias casing and conflict rules, then projects the shared linked
occurrences into one workspace edit. A constructor rename edits its declaration,
expressions, patterns, and singleton and union refinements. An alias-base rename
edits the alias declaration and written base occurrences without editing the
target ADT or constructor. Package source remains ineligible for workspace edits
even when the shared service exposes its constructor identity. A refinement
without a shared identity produces no definition or references, no
prepare-rename range, and no rename edits.
An invalid-final recovery projects the retained workspace base through all four
operations in the table above. Its final segment produces the ordinary empty
result.

The checked LSP cases cover direct and union selection in
[`adt-variant-refinement-navigation`](../../examples/specification/lsp/adt-variant-refinement-navigation/)
and generic, transitive, and imported aliases in
[`adt-variant-refinement-alias-navigation`](../../examples/specification/lsp/adt-variant-refinement-alias-navigation/).
They verify empty projected results for invalid arity and union identity,
preservation through canonically equal generic aliases, and separation of alias
and constructor edits.
The checked
[`adt-variant-refinement-invalid-final-recovery`](../../examples/specification/lsp/adt-variant-refinement-invalid-final-recovery/)
case covers direct base-only projection, empty final segments, the
empty external-origin boundary, inbound UTF-16 after a non-BMP scalar, and
preservation of an unsaved overlay after a failed request.
The character position at the end of a line is valid and preserves half-open
selection behavior. After `params.textDocument.uri` selects a retained source,
the request must contain exactly one direct `params.position` object. That
object must directly contain both `line` and `character`; a missing or duplicate
`position`, a position outside `params`, a missing member, or a member nested in
another object is invalid. A coordinate that is negative, non-integral, too
large for the server's coordinate type, beyond the retained line, or outside
the retained source returns the JSON-RPC Invalid Params error. It does not
become a successful empty completion result, `null` hover, signature-help, or
definition result, empty reference result, `null` prepare-rename result, or
empty rename edit. For rename, this position error also takes precedence when
`newName` is missing or is not an identifier. A valid retained-source position
with a missing or invalid direct
`params.newName` returns an empty edit without selecting a symbol or collecting
references. A valid position that selects no supported symbol still succeeds
with `null`, an empty list, or an empty rename edit as appropriate for the
request.
An invalid hover, completion, signature-help, or navigation request does not change
the retained snapshot or a later result for the same valid saved selection.
This includes an invalid-final base selected from an unsaved overlay after the
corresponding disk text changes. Inbound positions use the overlay's UTF-16
coordinates before shared selection, including a one-scalar token immediately
after a non-BMP scalar.

Shared navigation treats `begin` and block `defer` bodies as lexical scope
boundaries. Definition, references, prepare-rename, and rename link a local
binding to uses in nested cleanup bodies while excluding uses after the
binding's closing `end`. These boundaries apply wherever `begin` is an
expression, including call arguments, list elements, and record field values.
References from either deferred form keep the registration-point binding
identity after a later `let` shadows its name, as specified by
[name resolution](name-resolution.md#value-calls-and-shadowing). For example,
in `let value = 1`, `defer consume(value)`, `let value = 2`, the deferred use
selects the first binding; a following use selects the second. References and
rename edits for the first binding do not include the second binding or its
uses. A short `defer Expr` ends with its operand, not a separate `end`, so it
does not extend a navigation scope across subsequent body lines. An explicit
`begin` operand retains its own nested scope and rename-conflict rules. A binding
introduced by `let` starts after its complete initializer, so a same-spelled
call inside a multiline `begin` initializer can still select the preceding
function identity. Handler
operation clauses apply the same rules when their expression is a `begin`.
These nested scopes also participate in rename conflict prediction. Renaming a
cleanup-body local binding to a visible enclosing function parameter returns
`rename.conflict` and no edits. Equal names in disjoint sibling `begin` scopes
do not conflict, so a rename that makes those local names equal succeeds.
Expression-position recovery for an invalid `defer` leaves later local
definitions, references, prepare-rename selections, and rename edits
available.
When an unterminated `begin` or block `defer` recovers at a following top-level
declaration, that declaration retains its own navigation scope. Its parameters
and local bindings resolve only within the following declaration; the open
cleanup form cannot absorb them or link them to names in the preceding
declaration. Definition, references, prepare-rename, and rename all inherit
this boundary from the shared language-service snapshot. The MCP navigation
adapters inherit the same boundary when they capture a saved snapshot.
For a selected valid-cased, unrecovered workspace effect declaration,
references include every structurally complete bare effect-row occurrence on
functions, tests, handlers, and function types, every handler `for` target,
and every `perform
Effect::operation(...)` qualifier in saved workspace sources that declare the
same module. The declaration and each supported occurrence select the same
effect identity. The operation leaf remains a separate effect-operation
identity.
Structurally complete qualifiers in function contracts, hole `satisfy`
predicates, schema field `where` predicates, and schema validation predicates
use the same identity and reference set. Recovery of another predicate token
does not remove a structurally complete qualifier. A `perform` qualifier also
remains in the set when its operation path and closing `)` are present but its
argument list needs recovery. A missing operation path, opening `(`, or closing
`)` excludes that qualifier.
An unrelated parse error in the same saved source does not remove structurally
complete effect occurrences from that shared set.

Effect reference lookup requires one valid-cased workspace effect declaration
for that name and module. Outside the imported-workspace case below, it
excludes qualified imported or package effects,
generic effect-row parameters, duplicate declarations, invalid-cased or
unresolved names, recovered effect rows, handler targets whose effect path
requires recovery, incomplete `perform` qualifiers, and equal spelling in
another module or symbol class. Recovering a missing handler `for` separator
does not by itself exclude a structurally complete bare or qualified target;
the target keeps its effect identity while the parser reports the separator
diagnostic.
Comments and strings do not contribute references.
Effects, handlers, and effect operations remain unsupported for rename.

A public, valid-cased workspace effect can also be selected through one
parse-clean, unambiguous workspace import. The written import may name the
effect through its full module path or through a unique implicit leaf alias.
An exact full written import path takes precedence over a colliding implicit
leaf alias. Selecting the declaration, a bare same-module occurrence, or an
eligible qualified effect-name leaf returns the public effect declaration as
the definition.
For that imported identity, references combine the bare occurrences in saved
workspace sources that declare the effect's module with qualified occurrences
through the resolved import in the importing module. Each qualified reference
range covers only the effect-name leaf; the module or import qualifier is not
part of the range. Private effects, ambiguous or recovered imports,
dependency-package and standard-library effects, effect operations, handlers,
and generic effect parameters do not enter this imported-effect reference set.
The declaration and references remain unsupported for rename. Executable
coverage is provided by
`examples/specification/mcp/references-workspace-imported-effect`.

For a selected parse-clean workspace effect operation, references include each
complete `perform Effect::operation(arguments)` operation-name leaf in saved
workspace sources that declare the same module. If the owning effect is public,
references also include complete
`perform module::Effect::operation(arguments)` operation-name leaves reached
through one parse-clean, unambiguous workspace import. The written qualifier
can use the full module path or its unique implicit leaf alias. An exact full
path takes precedence over a colliding implicit leaf alias. References also
include each
structurally complete matching operation-clause heading in a parse-clean
same-module handler whose bare `for` target resolves to the owning effect.
The declaration, every included leaf, and every included heading select the
same module, owning-effect, and operation identity. Each returned range covers
only the operation name. A definition request at any of those forms returns the
owning effect-operation declaration. `includeDeclaration` controls whether LSP
adds that declaration before the sorted shared references.

Effect-operation lookup requires one unrecovered owning effect declaration and
one unrecovered operation declaration for the module, effect, and operation
names. An imported operation additionally requires an explicit workspace
import that resolves to the public owning effect; equal spelling does not infer
an operation identity. Lookup excludes duplicate declarations, ambiguous or
recovered imports, package-backed and standard-library declarations,
generic-effect-qualified paths, invalid-cased names, and unresolved,
incomplete, recovered, or additionally qualified operation paths. An operation
leaf is also excluded when its argument list requires syntax recovery, even if
the adjacent effect qualifier remains eligible for effect references. A clause
heading is excluded when its handler declaration is duplicate or recovered,
its heading is duplicate or recovered, or its `for` target is qualified,
imported, package-backed, unresolved, or ambiguous. Unknown operation names
and equal spelling in another effect, module, symbol class, comment, or string
do not enter the result. Clause parameters and bodies keep their separate
binding and navigation behavior. The adjacent effect qualifier keeps its
separate effect identity.

For a selected parse-clean workspace handler declaration, references include
each complete bare handler name in a short
`handle Body with handler(arguments)` expression and in every entry of a
terminated expression-body or block-body handler list. The application must
come from a saved workspace source that declares the same module. Handler
arguments and both terminated body forms retain the ordinary nested navigation
and semantic-token classifications of their contained expressions and body
lines. If the handler is public, references also include complete qualified
handler-name leaves reached through one parse-clean, unambiguous workspace or
retained direct-dependency import. A workspace qualifier can use the full
module path or its unique
implicit leaf alias. An explicitly aliased workspace import still permits the
full module path, but neither the written alias nor the module's leaf name
becomes an implicit qualifier. A retained direct-dependency qualifier can use
the full module path or its unique import alias: the written alias when one is
declared, otherwise the implicit leaf alias. An exact full path takes
precedence over a colliding alias. A dependency application selects the public
handler only when its module is exported by that exact retained package
revision. The package, module, declaration, and selected
project remain part of the identity. The declaration and each included handler
name select one identity, and every returned range covers only the handler-name
token.

Handler applications inside an `if` / `else if` chain without a final `else`
retain the same definition and reference behavior. Only written applications
contribute source reference ranges; the implicit unit fallback creates no
handler reference or navigation target. The
[conditional source contract](source-surface.md#conditional-expressions) owns
that structural distinction.

A definition request at an eligible application returns the workspace
declaration or the canonical retained `veln-pkg:` declaration. LSP references
contain only matching saved-workspace applications from the selected project.
`includeDeclaration` prepends a workspace declaration to the sorted shared
references, but it never adds a package declaration.

Handler definition and reference lookup require one unrecovered declaration
for the complete owner identity. A dependency handler must be public, valid
cased, exported, and owned by a retained direct dependency. Lookup excludes
private or non-exported dependency handlers, duplicate or recovered
declarations, ambiguous or recovered imports, transitive-dependency
declarations, and unresolved, incomplete, recovered, or wrong-kind handler
paths. Selecting a wrong-kind handler-name leaf does not
fall back to definition or reference results for the value, type, or other
symbol named by that path. Equal spelling in another module or symbol class,
including a handler parameter or operation-clause binding, does not enter the
result. Comments and strings do not contribute handler references. An
unrelated parse error does not remove a complete parse-clean handler
occurrence.

Imports that repeat the same dependency package and module are ambiguous even
when they use different explicit aliases. None of their full paths or aliases
grants handler navigation. A syntax-recovered dependency import does not make
a separate parse-clean import for that package and module ambiguous. The
parse-clean import can still grant handler navigation.

Declaration uniqueness includes handlers from non-exported dependency source
files. An otherwise eligible exported handler is therefore ambiguous when a
non-exported source in the same retained package declares the same module and
handler name.

Standard-library handler selection is a separate supported surface. It accepts
one public, valid-cased, unrecovered handler declaration in an exported module
of the retained embedded `std` snapshot. A complete qualified application
reaches that declaration through one parse-clean, unambiguous `std` import by
using the standard-library-relative module path, the canonical `std::`-qualified
module path, or its unique import alias. The import can spell the same module
with or without the `std::` prefix. All three application spellings select one
package and module identity. An exact module path wins over a colliding alias.
Selecting any matching complete application in the accepted project snapshot
returns the canonical `veln-pkg:` declaration as its definition and the
deterministic set of matching application locations in that project as its
references. Each returned range covers only the handler name. LSP omits the
package declaration from references even when `includeDeclaration` is true.
Applications in retained standard-library source or another accepted project
do not enter that reference set. Comments and strings do not enter it either,
including when their text has the same application spelling.
Equal module and handler names in a direct dependency or the workspace remain
separate owners and do not replace the selected `std` declaration or enter its
reference set. Each accepted project snapshot keeps the exact retained `std`
revision in the definition URI. Two snapshots with different standard-library
source bytes therefore return distinct canonical `veln-pkg:` identities while
unchanged dependency and workspace owners keep their identities.

The checked standard-library guards reject a private, non-exported,
invalid-cased, duplicate, or recovered handler declaration. Repeated
parse-clean imports of the same `std` module are ambiguous and grant no route,
including when one import uses the relative module spelling and another uses
the canonical `std::`-qualified spelling.
A standard-library import alias grants no route when the same qualifier is
also the implicit leaf alias or written explicit alias of a parse-clean
workspace import. Selecting an application through that colliding qualifier
returns the existing empty definition and reference results; the exact
standard-library module path remains a separate route.
A parse-clean exact imported module route owns its qualifier before handler
eligibility is considered. If that exact route is duplicate, ambiguous, or
does not provide the selected handler, lookup returns the empty result instead
of falling back to an unrelated workspace, dependency, or standard-library
alias with the same spelling. Likewise, several parse-clean package imports
that claim one alias remain ambiguous even when only one route could provide
an eligible handler.
A recovered import grants no route, but it does not make a separate
parse-clean import ambiguous. A recovered exact-path import does not block a
separate parse-clean unique alias. These rejections return the existing empty
definition or reference result.
Transitive-package, mismatched-package, unresolved, incomplete, additionally
qualified, test-only, and wrong-kind standard-library handler inputs keep
their existing definition and reference results. A valid direct-dependency
handler selected through the mismatched package keeps that package's result;
the other rejected inputs return the empty result. Processing any such input
leaves an unrelated valid standard-library handler's definition, references,
canonical `veln-pkg:` URI, and source ranges unchanged.

For a selected workspace schema declaration, `textDocument/references` returns
the declaration when requested plus `decode`, `encode`, runtime-validation,
and directly resolved
schema-composition path leaves that resolve to that schema in workspace
sources. Composition references include direct fields and both supported
repeated-payload spellings. An eligible public schema alias has its own
declaration identity and returns the `decode`, `encode`, runtime-validation,
direct-composition,
`Repeat`, and array-payload leaves that resolve to that alias, without merging
them into its direct public workspace schema target. Workspace alias chains are
not eligible. An eligible public package alias in an exported retained
direct-dependency or standard-library module can resolve through a finite,
acyclic chain of public aliases to an exported public schema in the same
package. An eligible alias in the standard-library `prelude` module is also
selectable by its bare name or an explicit `prelude::` qualifier in
composition, `decode`, `encode`, and runtime-validation leaves when `prelude` does not resolve as a
written import. An exact workspace or package import named `prelude` instead
selects that import's schema-alias identity across direct, `Repeat`, array,
`decode`, `encode`, and runtime-validation leaves. A collision between exact workspace and package
imports selects neither identity and does not fall back to the standard
library, regardless of import order. For a bare name, a same-named local
schema or schema alias blocks implicit prelude fallback in every leaf. Because
composition also admits the type namespace, a same-named local type or type
alias additionally blocks the fallback there, but does not block it in
`decode`, `encode`, or runtime validation. A syntax-recovered local schema alias with no target also
blocks bare fallback in every leaf. A local declaration does not block the
explicit qualifier.
Although a written import named `prelude` reports `name.reserved`, a
parse-clean reserved import still participates in this navigation precedence.
Syntax-recovered imports remain excluded.
When a selected standard-library alias is ineligible, references return the
existing successful empty result. That declaration remains distinct from a
same-spelled standard-library schema and blocks fallback to the schema instead
of becoming or merging with its identity.
Package aliases do not enter the workspace alias identity. Alias
declarations are not included when declaration inclusion is false. Definition
and rename support do not expand to schema aliases.

For both adapters, an eligible workspace declaration is included when the
request enables declaration inclusion and is excluded when it does not. LSP
uses `includeDeclaration` and always excludes package declarations. MCP uses
`include_declaration` over the same shared navigation result. In project-wide
scope, it additionally includes the canonical `veln-pkg:` declaration for an
eligible direct-dependency or standard-library selection. In single-file
scope, it can include only a workspace declaration in the captured source.
This adapter difference does not change the shared symbol identity or
workspace reference set.

Same-module bare schema and alias paths can resolve to their selected identity.
Imported-module uses must be named by an accepted qualified path. Schema
composition and operation paths also accept a unique implicit leaf import
alias. For those paths, an exact full written import path takes
precedence over a same-spelled implicit leaf alias. Otherwise, an implicit
leaf alias selects a schema identity only when it is unique across
workspace and package imports. Conflicting exact imports select no identity.
Two parse-clean imports of the same dependency package and module under
different explicit aliases remain valid schema routes. Either alias and the
exact full module path resolve the same schema identity. Repeating the same
package, module, and alias is a duplicate and grants no dependency schema
visibility. A syntax-recovered dependency import also grants no dependency
schema visibility. A written import does not make the
imported schema or alias available as a bare schema path. It does not add
module-qualifier, recovery, or rename behavior for
schemas.

A rename request that would create a same-namespace duplicate or a provable
ambiguity in an affected module or lexical scope returns JSON-RPC invalid
params with code `-32602`. The error payload preserves the shared
`rename.conflict` code and includes the selected symbol class, requested name,
conflicting declaration location, and affected scope. The request returns no
workspace edits in that failure response.

Recovery rename uses the same identifier-class validation for selected
recovery declarations and bindings. Type and constructor recovery replacements
must start with an ASCII uppercase letter. Function and value-binding recovery
replacements must start with an ASCII lowercase letter. A selected recovery
rename edits the retained invalid declaration and every linked in-scope
reference returned by the shared recovery selector. The same conflict failure
shape applies when a recovery rename would create a predictable same-namespace
or lexical duplicate. A class failure, conflict failure, unsupported
selection, ambiguous recovery selection, incompatible role, shadowed
occurrence, qualified occurrence, local-binding initializer occurrence, or
out-of-scope occurrence returns no workspace edits.

Lexical conflict prediction rejects same-scope declaration duplicates
independently of edited references. Lexical shadowing checks preserve an
unedited occurrence when the complete edit would leave that occurrence bound
to the same local binding or clause parameter. A handler operation clause
parameter can be renamed to an enclosing handler context parameter's name when
the edited declaration and references remain bound to the clause parameter. A
handler context parameter can be renamed to a clause parameter's name only when
the edited references stay outside the clause parameter's lexical scope.
Otherwise, the existing clause parameter is the reported conflict. A
lexical affected scope has `kind: "lexical"` and includes the file plus source
start and end offsets.
When a local binding conflicts with a function rename, the reported conflict
location is the binding declaration. Function declarations and test
declarations share the function rename namespace, so either declaration can
block the other. When a function rename is captured by a function parameter or
result binding in an affected lexical scope, the reported conflict location is
that parameter or result-binding declaration. Handler context parameters and
operation-clause parameters are lexical bindings for this function-rename
capture check. When an edited bare function call or bare function-value
reference would bind to one of those handler parameters after the complete
edit, the reported conflict location is the handler parameter declaration.
When an unused handler operation clause parameter is renamed to another
parameter in the same clause, the reported conflict location is the existing
clause parameter declaration.

Module conflict prediction checks workspace modules where the renamed symbol
would be visible after the complete edit, including requested-name occurrences
that were not references to the selected symbol before the rename. A module
affected scope has `kind: "module"` and the module name. Type conflict
prediction uses the current top-level type namespace, so a selected source type
cannot be renamed to the name of a type declaration or visible type alias in an
affected module.
Constructor conflict prediction uses the current constructor namespace for the
selected ADT and bare constructor expression and pattern uses in modules where
the renamed constructor would be visible after the complete edit, including
visibility through an imported public type alias that re-exports the selected
ADT. Equal-spelled effect operation declarations and handler operation clause
headings do not participate in constructor conflict prediction and are not
constructor rename references.
Function conflict prediction checks bare call targets and bare function-value
occurrences in modules where the renamed function would be visible after the
complete edit.

For a workspace public function alias, prepare-rename and rename select the
alias identity at its declaration and at calls that resolve through the alias.
Rename edits the alias declaration and those alias calls. It does not edit the
target function declaration or direct calls to that target. Workspace type
aliases remain unsupported by general LSP prepare-rename and rename. The shared
variant-refinement rules above permit both operations when the selected alias
is the written base of a complete valid refinement or an eligible invalid-final
recovery. The edit retains the alias identity and does not rename the target
ADT or constructor. The MCP rename tool supports the separate alias identity
as specified in [mcp.md](mcp.md#rename).

A rename request without a selected supported workspace symbol returns an empty
workspace-edit `changes` object, and prepare-rename for the same position
returns `null`.

The retained dependency input contains the package identity, captured package
snapshot, manifest export paths, and canonical virtual-source catalog derived
from the same identity and snapshot. A qualified call through
`use module from "package"` can resolve to a function in that dependency only
when the dependency identity matches, the function's source is listed in
`[lib].exports`, and the function is public.
An invalid-cased exported dependency source path is excluded from the retained
public export set, so it cannot produce a dependency definition result. A
valid sibling export in the same dependency remains visible.
If a retained dependency declaration has an invalid source identifier casing
record, it is not eligible for dependency definition results.
The dependency source field can be `path`, `vendor`, or `mirror` when it names
an already available package root. A `git` field can name an already available
repository tree through the same local path and local `file:` URL spellings
accepted by package locking. Remote git URLs are retained only when their
selected repository tree is already materialized by another operation; the LSP
server does not materialize them. A git dependency is retained only when it
declares exactly one selector: `rev`, `tag`, or `branch`. When `subdir` is
present, it must be a non-empty repository-relative path with no root or
parent-directory component, and it selects the package root below the available
repository tree. The source kind and physical root are not part of the
retained package location. Equal package identity, dependency manifest bytes,
and distribution source bytes produce the same dependency `veln-pkg:` URI
across those source fields and physical roots. A manifest or included-source
byte change produces a different snapshot URI.

Before publishing diagnostics for a consumer update, the server captures the
consumer project, its open-document overlays, and its direct dependencies once.
Diagnostic analysis and the retained navigation state consume that same
capture. A source or dependency change after capture cannot make one
publication analyze a different workspace or dependency revision from the
revision used by navigation. A successful publication atomically replaces the
retained workspace and dependency layers. Equal captured workspace sources,
manifest bytes, and distribution source bytes reuse the corresponding prepared
layers. Successfully accepted changed bytes invalidate navigation derived from
the replaced layer. A changed dependency also makes the captured consumer
analysis use newly derived source-ADT variance classifications.
Declaration identity and generic arity do not suppress this refresh. The
[package virtual-source lifetime](package-virtual-sources.md#package-virtual-sources)
defines how earlier snapshot URIs remain resolvable.
An incompatible named-generic argument, function input, variadic element,
function result, or effect set is a publication rejection. The server publishes
the applicable diagnostic but does not replace either retained layer.
Definitions and signatures stay on the complete previous successful workspace,
including its accepted open-document overlays. The active package URI and
virtual-source bytes stay on the previous successful dependency capture. A
workspace or package declaration, signature, source, or URI seen only in the
rejected capture is not readable. If no complete capture has succeeded,
workspace and dependency navigation and virtual-source reads remain empty.
Closing an overlay selects the saved source for a new capture; if that capture
is rejected, navigation continues to use the previously accepted overlay. A
later successful open, change, or close replaces both retained layers as one
state transition. Other semantic diagnostics do not reject a captured state
and can accompany its publication.
If project rediscovery fails, the server publishes an empty diagnostic list for
each URI previously published for that project, and the complete current
dependency layer stays active. Definitions, signatures, and virtual-source
reads therefore continue to use the prior successful snapshot, including when
that snapshot carries source-ADT and function variance facts. No source or
signature from the failed discovery is exposed. After successful rediscovery, a dependency that fails
identity, source-root, snapshot, manifest, or catalog validation is absent from
the replacement layer. An export-validation failure also removes the dependency
unless every reported failure is a source-path invalid-case diagnostic. Those
diagnostics exclude only the affected exports, so valid sibling exports remain
available from the replacement layer.

The retained standard input has the reserved `std` identity and the same
snapshot, export, and catalog boundaries. Bare and `prelude::` calls resolve
public functions and supported public function aliases from the exported
standard prelude. A function parameter or local binding with the same name
shadows the bare prelude fallback at call sites in its scope; the same
standard function or supported function alias remains reachable through an
explicit `prelude::` call. A qualified call through `use module from "std"`
resolves a public function or supported public function alias only from an
exported standard source. Private declarations and declarations in
non-exported standard sources do not produce definition results.

`textDocument/definition` returns a dependency or standard declaration with
the exact canonical `veln-pkg:` URI from the retained catalog. It does not
convert the location to a `file:` URI. It exposes neither a dependency
materialization path nor a standard-library build path. Workspace definitions
continue to use `file:` URIs. Private functions and functions in non-exported
package sources have no package definition result. A public module immutable
value in an exported standard source can return its retained declaration as a
definition. Its package declaration is immutable and is not included in LSP
references or eligible for rename. Package declarations are
immutable locations:
`textDocument/prepareRename` returns no range for them, and
`textDocument/rename` returns no workspace edits for them. `textDocument/references`
returns no package locations for dependency or standard-library declarations
in this slice. Supported direct-dependency and standard-library public
function aliases return selected-project workspace `file:` locations for LSP
references. For a project-wide request, MCP returns those same workspace
locations and, when `include_declaration` is true, also includes the eligible
canonical `veln-pkg:` declaration. A single-file MCP request does not include
that package declaration. Supported direct-dependency and standard-library
public type aliases return workspace references under the same LSP and MCP
declaration policy. An ordinary direct-dependency type-alias reference can also
return its retained declaration. An ordinary standard-library type-alias
reference cannot; only the valid-refinement exception above permits definition
on its written base.
Unsupported schema-alias origins or scopes and public function aliases with
unresolved, non-function, or invalid-cased targets do not produce definition
or reference locations. Public type aliases with transitive, unresolved,
non-type, or invalid-cased targets do not produce ordinary type-reference
definition or reference locations. The valid-refinement exception above
permits only definition on the written base after the complete refinement
resolves.

`veln/virtualDocument` accepts an exact `veln-pkg:` URI retained by the server
and returns its UTF-8 source text. The returned text preserves the captured
source bytes, including line endings. An unknown or noncanonical URI produces
a JSON-RPC invalid-params error. The request does not normalize the URI or read
a filesystem fallback. A later physical dependency edit does not change the
text returned for an already retained URI.
For standard-library definitions, a server resolves only the URI owned by its
retained `std` revision. A server retaining an earlier revision does not resolve
the URI for a later revision, and a server retaining the later revision does
not resolve the earlier URI. Neither definition nor virtual-document output
exposes a standard-library build path.

The VSCode extension registers a definition provider for Veln filesystem
documents and a `TextDocumentContentProvider` for `veln-pkg`. Following a
dependency definition therefore requests the exact returned URI through
`veln/virtualDocument` and opens the result as provider-backed content. If
VSCode's URI object displays a different string for the same provider-backed
document, the request still uses the canonical URI returned by the server.

For a private target function reference written as `target::name` from the
exact `.test.veln` companion, `textDocument/definition` returns the private
function declaration location in the target `.veln` source when the companion
writes an explicit `use` for that target. `textDocument/prepareRename` returns
the selected function-name range for the same accepted identity.

`textDocument/references` for a private target function identity returns the
same declaration and reference set that rename edits. Handler operation clause
calls to the target function are references when the call resolves inside the
target source.

`textDocument/rename` for that identity returns workspace edits for the target
function declaration, valid call or function-value references in the target
source, same-module public function-alias targets in the target source, and
valid qualified call references in the exact matching companion. A same-named
companion-local declaration, bare companion reference, target callable
parameter, target local `let` binding, or target pattern binding is a different
symbol and is not edited inside the binding's scope. Record field labels and
field accesses that use the same text are not function references. In
`let name = name`, the initializer reference remains part of the production
function identity when it resolves before the local binding starts. Valid target
references after nested blocks, including `else if` branches, remain part of the
production function identity. Calls through another qualifier, companion
function-value references, companion public-alias targets, comments, and string
literals are not edited.
Definition, prepare-rename, and rename requests whose selected text is inside a
comment or string literal do not identify the private target function. Wrong
companions, `_test.veln` integration modules, and references through a target
dependency do not receive private-function definition or rename results.

Direct conditional bodies introduce branch-local binding scopes for definition,
references, and rename. A local enters scope after its complete initializer and
leaves at the next sibling header or conditional `end`, even when that delimiter
shares the initializer's line. A later `else if` condition sees enclosing
bindings, not the preceding branch's locals. Selecting a declaration with no
uses still permits a declaration-only rename; same-spelled calls in sibling
bodies or after the conditional keep their enclosing function identity. These
rules do not require formatting the source first, as checked by the example at
`examples/specification/lsp/direct-conditional-tail-let-navigation/`.
Direct block `defer` is recognized as a block opener in any conditional body,
including inside grouped expressions. Its closing `end` does not terminate the
enclosing function's navigation range. Deferred references keep registration-point
binding identity.

Definition and rename use the same open-document overlays as workspace
diagnostics. Unsaved target or companion text can provide the declaration and
reference locations used in the response.

For a handler operation clause binding, `textDocument/definition` returns the
binding location from the operation clause parameter list.
`textDocument/references` returns the binding and ordinary expression
references inside the clause body. `textDocument/prepareRename` returns the
binding range, and `textDocument/rename` edits the binding and references in the
clause body. Record field labels and field accesses that use the same text are
not binding references.

For a handler context parameter, `textDocument/definition` returns the binding
location from the handler parameter list when an ordinary clause-body
expression selects that parameter. `textDocument/references` returns the
binding and ordinary expression references inside operation clause bodies.
`textDocument/prepareRename` returns the binding range, and
`textDocument/rename` edits the handler parameter binding and matching
clause-body references. A same-named top-level function is not selected by a
clause-body reference that resolves to the handler context parameter. A
same-named operation clause heading is not a handler context parameter
reference and receives no context-parameter definition, references, or rename
edits. A same-named operation clause parameter shadows the handler context
parameter inside that operation clause and is renamed as a separate local
binding.

## VSCode Integration

The VSCode extension contributes the `veln` language, the TextMate grammar,
semantic token types and modifiers, and activation for Veln files. On
activation, it starts the command configured by `veln.server.path` with the
`lsp` argument. The default command is `veln`.

The extension waits for the `initialize` response and sends `initialized`
before synchronizing documents or registering server-backed providers. It
registers full-document semantic tokens only when the server advertises full
support with a token-type and token-modifier legend. The registered legend
uses the connected server's arrays in their advertised order; the extension
does not assume the legend of the toolchain used to build it. A server without
full semantic-token support leaves TextMate highlighting available. Definition
registration likewise requires the advertised definition capability.
Initialization failure is reported in the Veln output channel and leaves these
providers unregistered.

Before requesting tokens, the extension sends the current document text to the
server, so highlighting follows unsaved editor content.

The extension also registers a `veln` diagnostic collection. It starts
workspace diagnostics for VSCode workspace folders that contain `veln.toml`, or
for nested manifest directories when the VSCode workspace folder is a larger
repository. Manifest roots stop nested discovery so vendored dependencies are
not initialized as separate workspace roots. If a workspace folder has no
package manifest and no nested manifest roots, the extension keeps that folder
as an anonymous package root. Nested manifest discovery ignores `.git` and
treats `target` as an ordinary directory.
Open Veln documents outside resolved roots still receive document-scoped
diagnostics. The extension listens for `textDocument/publishDiagnostics`
messages from the language server and shows the primary range, message,
severity, code, and source in the Problems pane. It does not copy LSP
`relatedInformation`. For example, a [constant-zero `Int` divisor](types.md#constant-integer-divisors)
is marked at the divisor, but the related note for the complete operation is
not displayed by the extension.

The `veln.server.trace` setting controls protocol tracing in the Veln output
channel. `messages` logs compact request, notification, and response summaries.
`verbose` logs JSON messages with large document text redacted.

### Generated Editor Assets

Run `pnpm --filter veln-language generate:syntax` from the repository root after
changing lexical facts or semantic token declarations. This command requires
Rust and projects the toolchain's public lexical facts into editor metadata.
It regenerates the TextMate grammar, bracket and comment configuration, and
Veln-specific semantic declarations in the extension manifest. Reserved words
must agree with the executable source-surface specification before generation
succeeds. Static assets follow the toolchain used for generation; they do not
change when a user selects a different server executable.

`pnpm test:vscode` checks the metadata and generated assets without updating
them. A stale asset fails with the regeneration command. The suite tokenizes
compiler-projected examples with TextMate and Oniguruma, checks initialization
and capability boundaries, and connects the extension providers to the built
`veln lsp` executable to verify unsaved changes, diagnostics, token decoding,
and dependency virtual-document navigation.

TextMate provides lexical fallback rather than full parser or semantic
classification. Contextual markers may receive keyword highlighting outside
their grammatical context. String and number patterns remain editor templates;
lexer comparisons check the shared valid corpus, not every malformed input.

## Boundaries

Implemented support includes:

- TextMate fallback highlighting and editor-neutral semantic token records.
- Full-document semantic token legend and relative integer encoding.
- Stdio lifecycle, diagnostics, hover, completion, signature-help, definition,
  references, formatting, prepare-rename, and rename responses described above.
- Workspace and document-scoped diagnostics with compiler messages, UTF-16
  primary and related ranges, unsaved overlays, source-casing diagnostics, and
  selected-project isolation.
- Navigation for workspace declarations, exact companions, handler bindings,
  embedded standard-library exports, and admitted direct dependencies.
- Canonical `veln-pkg:` virtual-document reads for retained package sources,
  including private and non-exported distribution sources when publication
  permits them.
- VSCode activation, semantic tokens, Problems-pane diagnostics, and the
  `veln-pkg:` content provider.

The server does not implement range or delta semantic-token requests. Hover is
limited to valid explicit import aliases and members selected through them.
Completion is limited to the call-site declaration contexts specified in
[Call-site Declarations](call-site-declarations.md#declaration-behavior) and
qualified members reached through valid explicit import aliases.
Signature help is limited to source function calls that resolve through the
saved workspace and retained package snapshot. General dependency search,
definition, and rename remain
limited to the supported public and snapshot-bound declaration classes above.
Unsupported symbols, invalid source modules, wrong package snapshots, comments,
strings, field labels, and out-of-scope bindings return no selected symbol,
range, or edits. Rename rejects identifier-class changes and predictable
namespace or lexical conflicts with a structured failure and no workspace edit.
Formatting returns one whole-document `TextEdit` when the formatted text
differs from the current document and an empty edit array when it is unchanged;
it does not return a multi-file workspace edit. It uses the same accepted-source
formatter as [`veln fmt`](command-fmt.md#formatting-rules), including
preservation of an explicit import's `as alias` clause before its optional
package source and the same eligible migration of nested short-handler chains
and chains that mix short and terminated expression-body forms. A single short
handler with eligible body or handler-entry comments also becomes a terminated
expression-body list. A comment-free single short handler around an ordinary
expression stays short; comments on later sibling expressions do not trigger
migration. Eligible comment-bearing single short handlers and short-only or
mixed chains also migrate when an ordinary handled expression retains multiline delimiters. The
same comment-ownership retention boundaries apply as in the format command.
A directly nested chain ending in `begin Body end`, or with an existing
innermost handled block, also supports comment-preserving migration to one
block-body list. The block stays explicit, and body and entry comments keep
their owners under the format command's
[block-chain ownership rules](command-fmt.md#block-chain-comment-ownership).
A single handler around `begin` keeps its expression form. If those rules
require whole-file preservation, LSP formatting returns no edits. This includes
a comment on a disappearing `begin` boundary, an unsupported entry-internal comment owner such as an opening
argument delimiter, or an unsupported internal body owner. Examples include
branch and boundary comments in an `if`, leading `match`-pattern comments,
and nested handler entry-delimiter comments, including inside statements or
retained `begin` or terminated-handler contexts. Supported body-line, entry, and
retained-boundary comments inside a terminated handler context do not themselves
require preservation; they stay with the nested handler's subjects under the
format command's rules. An uncommented match or nested handler does not
itself require preservation. A block-chain migration whose context cannot parse
in the destination handler list also requires preservation. These cases return
an empty edit array rather than an edit that formats unrelated text in the
document.
A direct terminal `match` also becomes the sole expression in a handled block
and keeps its delimiters. Short-only and mixed short/terminated chains of at
least two handler forms support comments under the
[format command's terminal-match ownership rules](command-fmt.md#formatting-rules).
Supported match, arm, entry, and context comments retain their subjects; this
includes leading arm-pattern comments on that terminal match, not arbitrary
matches nested inside a block or context. A match already written as the sole
expression of a handled block also keeps its delimiters, including with
supported comments. Comment ownership is checked across that complete handler,
including entries and context expressions. If an unsupported owner would move,
the whole document remains unchanged and LSP returns no edits, including for
unrelated declarations and final-newline normalization. Examples include a
comment on a removable scrutinee or arm-value grouping delimiter, or an
unsupported argument delimiter in an entry or nested context. Supported comments
on the existing block's retained `with` and closing `end` still allow canonical
formatting. When outer short handlers or terminated expression-body lists merge
into that block, the ownership check includes all merged entries and contexts.
An unsupported owner in an outer context returns no edits for the whole
document, even when the inner block is safe on its own. Comments on disappearing
outer boundaries also require this no-edit result; only the inner block's
`with` and closing `end` are retained boundaries.
Matches nested in the scrutinee, arm values, or handler
contexts keep their independent rewrite boundaries. These migration and
retention rules also apply inside nominal handler operation bodies. An
independent match that requires whole-file retention makes LSP return no edits,
even when unrelated declarations could otherwise be formatted. The same no-edit
result applies when terminal-match migration would move a context's `begin`
closing-`end` comment onto a handler entry, under the format command's ownership
rules. Supported context header and body comments still allow migration.

A terminal delimited `if ... else ... end` also migrates with comments for a
single short handler, a terminated expression-body list, or a direct chain of
either form. Its complete conditional remains the sole block expression, with
branch ownership and delimiters intact. The
[format command's terminal-conditional ownership rules](command-fmt.md#terminal-conditional-comment-ownership)
keep condition, branch, boundary, entry, and supported context comments with
their subjects, including on subsequent passes over the resulting block.
Unsupported grouping, disappearing-boundary, context, or enclosing-separator
owners leave the complete document unchanged and return no edits. The same
no-edit result applies if formatting a condition, branch, or context argument
would take another subject's comment from the same physical line. This includes
conflicts between context arguments and applies to every entry, including outer
entries merged into an existing sole-conditional handler block. The same checks
apply when the conditional is already the sole expression of a handler block.
A context's `begin` closing-`end` comment also requires no edits if formatting
would move it outside that `begin`. This includes contexts in merged outer
entries and nested handler entries; a nested terminated handler can shield
comments in its block body, not in its entries' context arguments.
Retention includes unrelated declarations and final-newline presence. Sharing a
source line without an ownership conflict does not itself require retention. This does not extend
migration to arbitrary commented conditionals inside `begin` or other statements.
The shared formatter also preserves whether a
trailing comment belongs to an inner handler's closing `end`, a handler argument,
or the enclosing call when a handler expands across lines. It also preserves a
field access or postfix operator after a collection whose closing delimiter
moves past a trailing child comment.

## References

The authoritative implementations are `crates/veln-editor`, `crates/veln-lsp`,
and `crates/veln-language-service`. Their unit and protocol checks verify
the token legend, LSP encoding, completion, signature help, workspace
diagnostics, navigation, formatting, rename, and virtual-document boundaries.
The checked
[`callsite-presentation`](../../examples/specification/lsp/callsite-presentation/)
transcript pins completion items, empty completion results, signature-help
results, `null` signature-help results, the public semantic-token legend, and
complete encoded token data for a `callsite` declaration modifier, built-in
body reference, and ordinary same-spelled parameter, result, local, and pattern
bindings in the presence of a same-named function. Its completion and
signature-help requests also cover non-BMP UTF-16 positions, invalid-position
failures, bare ordinary and qualified `handle` function calls, the bare
`handle` operator boundary, and repeated successful results for the same
retained source after those failures.
The checked
[`variance-presentation`](../../examples/specification/lsp/variance-presentation/)
transcript pins the complete signature label and every parameter label for
covariant, contravariant, invariant, and irrelevant source ADTs plus function
input and result types. The checked
[`adt-variant-refinement-semantic-tokens`](../../examples/specification/lsp/adt-variant-refinement-semantic-tokens/)
transcript pins qualified and alias-qualified singleton, union, nested, local,
and expression-type-argument token classes and modifiers. A non-BMP scalar
before an expression refinement pins the encoded UTF-16 start ranges.
The checked
[`adt-variant-refinement-semantic-token-boundary`](../../examples/specification/lsp/adt-variant-refinement-semantic-token-boundary/)
transcript pins those classifications when an unrelated parenthesized
expression cumulatively exceeds the presentation parse-structure limit across
individually bounded continuation lines. An intervening multi-branch `if` with
`else if` continuations does not consume the following top-level boundary. The
over-limit expression does not suppress bounded refinement classifications or
their UTF-16 ranges on either side of that expression.
The checked `examples/specification/lsp/references-workspace-effect/` transcript
demonstrates declaration policy and UTF-16 conversion for effect and
effect-operation references.
The checked
`examples/specification/lsp/references-workspace-imported-effect-operation/`
transcript demonstrates imported operation definition, operation-leaf ranges,
declaration policy, deterministic ordering, and UTF-16 conversion.
The checked
`examples/specification/lsp/references-workspace-handler-operation-clause/`
transcript demonstrates shared operation selection from a handler clause
heading and operation-name-only locations.
The checked `examples/specification/lsp/references-workspace-handler/`
transcript demonstrates declaration policy and UTF-16 conversion for workspace
handler references. Focused LSP regressions cover retained direct-dependency
definitions, workspace-only reference results, and package-declaration
exclusion when `includeDeclaration` is true. They also cover a retained
standard-library definition, its readable virtual source, alias selection,
workspace-only references for both declaration settings, and private-handler
rejection. Shared-language-service regressions cover standard-library alias
collisions with implicit and explicit workspace import aliases, exact-route
blockers, and ambiguous package aliases. The checked
MCP transcript
`examples/specification/mcp/references-direct-dependency-handler/` covers the
same shared definition and workspace application set in one-based coordinates.
LSP unit regressions exercise every imported workspace-handler exclusion
specified above. They also verify that each rejected definition and reference
request leaves an unrelated valid handler definition and reference result
unchanged.
The checked
`examples/specification/lsp/saved-navigation-cross-adapter/` transcript covers
the invalid-position protocol boundary and repeats successful saved definition,
prepare-rename, and rename requests after failures. The
checked `examples/specification/lsp/cleanup-region-navigation/` transcript
covers definition, references, prepare-rename, rename, an edit-free
rename-conflict response, and an allowed equal-name rename across disjoint
`begin` scopes. It also covers nested cleanup scopes in call arguments, list
elements, and record field values. The
shared-language-service tests in
[`cleanup_scopes.rs`](../../crates/veln-language-service/src/tests/navigation/cleanup_scopes.rs)
and
[`navigation_rename_conflicts.rs`](../../crates/veln-language-service/src/tests/navigation_rename_conflicts.rs)
cover short deferred references across shadowing and rename conflicts with an
enclosing parameter. Editor classification tests in
[`handlers.rs`](../../crates/veln-editor/src/semantic_tokens/tests/declarations/handlers.rs)
cover a short deferred operand inside a handler operation followed by another
operation clause. The paired harness in
[`saved_navigation_conformance.rs`](../../crates/veln-cli/tests/toolchain_harness/saved_navigation_conformance.rs)
drives LSP and MCP from one unchanged workspace, converts both adapters to
retained source identities and one-based Unicode-scalar half-open ranges, and
compares complete definitions and reference sets across coordinate,
declaration, continuation, empty-result, failure, and preserved-state
boundaries. The comparison includes the retained declaration and linked
references for one shared invalid-cased recovery identity, with declaration
exclusion and inclusion. It also compares workspace module immutable-value
references with declaration exclusion and inclusion. The matrix also compares
an imported public handler definition and its complete declaration-inclusive
and declaration-excluding reference sets. For a retained direct-dependency
handler, it compares the canonical package definition and workspace-only
references, verifies that LSP omits the package declaration, and verifies that
MCP includes it exactly once when requested across continuation pages.
For a retained standard-library handler, it repeats that adapter comparison
across standard-library-relative, canonical `std::`-qualified, and unique-alias
applications and verifies the same LSP declaration exclusion and MCP
declaration-inclusive pagination behavior.
Focused regressions in
[`navigation_handler_references.rs`](../../crates/veln-language-service/src/tests/navigation_handler_references.rs)
and
[`standard_handler_owner_revision.rs`](../../crates/veln-lsp/src/tests/standard_handler_owner_revision.rs)
verify equal-name owner separation, exact retained `std` revision identity, the
complete standard-library rejection matrix, and empty LSP wrong-kind
projection without changing an unrelated valid identity.
The focused
[`standard_handler_project_isolation.rs`](../../crates/veln-lsp/src/tests/standard_handler_project_isolation.rs)
regression drives the default embedded standard-library loader with the public
`net::system` declaration, its retained standard-library-body application, and
separate workspace projects. It verifies exact virtual source bodies and
canonical locations while references contain only applications from the
selected project and expose no source or build path.
