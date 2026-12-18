---
role: specification
authority: normative
specification-coverage: usage=#workspace-selection; behavior=#saved-workspace-navigation; limits=#selection-state
update-when: The `veln mcp` stdio lifecycle, JSON-RPC request validation, workspace project selection, refresh transition, saved project diagnostics, saved navigation tools, MCP resources, tool schemas, or executable MCP cases change.
---

# MCP Workspace Projects, Resources, And Navigation

`veln mcp` runs a Model Context Protocol (MCP) server over standard input and
standard output. Standard output contains only newline-delimited JSON-RPC
messages. End-of-file ends the session successfully.

The current MCP surface contains language-reference, standard-library source,
standard-library package-documentation, admitted direct-dependency source,
and admitted direct-dependency package-documentation resources plus the
`workspace_projects`, `refresh_workspace`, `check_project`, `definition`,
`completion`, `signature_help`, `references`, `rename`,
`list_language_topics`, `search_docs`, and `read_doc` tools.
Initialization advertises
`resources` with
`listChanged: false` and `subscribe: false`, and `tools` with
`listChanged: false`.
The checked declarations under
`../../crates/veln-mcp/schemas/mcp/v1/` define the advertised input and result
schemas. The `check_project` result schema closes diagnostics, summary counts,
and the two analysis metadata shapes. Schema failures, unknown input fields,
`null` in non-nullable fields, and non-object inputs produce a JSON-RPC
invalid-params error. The `definition`, `completion`, and `signature_help`
inputs require one source plus positive JSON integer line and column
coordinates. An initial `references` input uses the same coordinate contract;
a continuation uses only its cursor. The `rename` input requires the same
source and coordinate fields plus a `new_name` string of 1 through 256 Unicode
scalars. Names outside that size range are protocol-invalid and do not invoke
rename.
`refresh_workspace` reports the stable `generation_failed` domain failure as an
MCP tool result with `isError: true`.

Request IDs are strings or JSON numbers. A request with a `null` ID is an
invalid JSON-RPC request. Numeric request IDs are returned unchanged in the
response, including fractional, exponent-form, and implementation-large
numbers. A malformed ID-less request object returns `Invalid Request` with a
`null` ID. A structurally valid notification has no response. `initialize`
requires the declared protocol version, client capabilities object, and client
name/version fields. Requests other than `initialize` fail before a successful
`initialize`. A second valid `initialize` in the same session fails. `ping`,
`tools/list`, and `tools/call` accept request metadata as `_meta.progressToken`
when the token is a string or JSON number. `tools/list` also accepts a string
`cursor` parameter; the current server still returns the complete tool list in
one response.

## Resources

`resources/list` returns the complete listed resource set in one response and
omits `nextCursor`. The list is sorted by URI UTF-8 bytes and contains no
duplicate URI. It includes the checked language-reference digest index, one
topic URI for each checked language-reference catalog topic, one
standard-library package-documentation index URI when embedded `std`
package-documentation generation succeeds, one standard-library
package-documentation status URI when that generation fails, one
standard-library source URI for each distribution source retained by the
embedded `std` package snapshot, and one dependency source URI for each
distribution source retained from an admitted direct-dependency package
snapshot. For each admitted direct-dependency snapshot, it also includes one
package-documentation index URI when generation succeeds or one
package-documentation status URI when generation fails. Module and declaration
package-documentation resources are readable only through exact URIs linked
from the package-documentation index or module Markdown; they are not eagerly
enumerated in `resources/list`.
`resources/list` accepts omitted parameters or request metadata. It
rejects a cursor, unknown field, `null`, or non-object parameters with
JSON-RPC invalid params.

The index resource has name `language-index`, title `Veln Language Reference`,
and media type `text/markdown; charset=utf-8`. Topic resources use their
topic identifier as `name`, catalog title as `title`, catalog summary as
`description`, and the same media type.
The [language-reference catalog](language-reference-catalog.md#current-contract)
owns the topic content and checked digest. A catalog content change therefore
changes the exact snapshot URIs used by language-reference resource fixtures
without changing the MCP list or read contract.

Standard-library source resources use the canonical `veln-pkg:` URI from the
embedded `std` snapshot virtual-source catalog. Their `name` is the package
relative source path. Their `title` is `Veln standard library source: {path}`.
Their media type is `text/x-veln; charset=utf-8`. They have no description.
Distribution membership controls publication, so private and non-exported
standard-library sources are readable. Test-shaped sources and paths absent
from the embedded distribution source set are not listed.

The embedded standard-library package-documentation resources come from a
checked bundle generated from the embedded `std` snapshot. MCP startup rejects
the bundle when its recorded digest is invalid or its snapshot digest does not
match the retained `std` snapshot. A retained standard-library source-byte
change rotates the snapshot digest, the `veln-pkg:` source URIs, and the
snapshot and documentation-digest segments of every embedded `std`
`veln-doc:` URI. Module and declaration identifiers remain stable when their
identity inputs remain unchanged. The bundle generator contract contributes to
the package-documentation digest. Changing that contract therefore changes the
documentation digest and every embedded `std` `veln-doc:` URI even when the
retained package snapshot is unchanged. A successful result lists only the
index resource with name `std-documentation-index`, title `Veln
package documentation: std`, and media type `text/markdown; charset=utf-8`.
The index Markdown preserves the package-documentation catalog metadata and
ordered module links. Exact linked module resources preserve module
documentation, source path, references, and ordered declaration links. Each
declaration link records the declaration kind and name, followed by its
canonical signature. Exact linked declaration resources preserve kind,
signature, documentation, contracts, constructors, doctests, expected
outputs, aliases, and references when those fields exist in the catalog. A
failed result lists only the status
resource with name `std-documentation-status`; its Markdown preserves the
ordered gate, code, message, and optional source span for each diagnostic.
The Markdown projection does not expose raw manifests, physical paths,
dependency selectors, environment values, or other data excluded from the
package-documentation catalog. Successful standard-library
package-documentation does not publish a separate status resource.

To find the [explicit numeric conversions](standard-library-numeric-constants.md),
read the `std` documentation index and follow its `num::float` or `num::int`
module link. The module lists its public conversion as a function declaration.

`resources/templates/list` accepts omitted parameters or request metadata and
rejects cursor, unknown field, `null`, or non-object parameters with JSON-RPC
invalid params. It advertises the canonical package-documentation module and
declaration URI forms with Markdown media type. Clients obtain exact readable
module and declaration URIs from index and module Markdown; template variables
are not a URI normalization or discovery surface.

Successful whole analysis by `check_project`, `definition`, `completion`,
`signature_help`, `references`, or `rename`, with no
`type.variant_refinement_private` or applicable generic/function-variance
diagnostic, atomically admits the captured workspace files and every valid
direct-dependency package snapshot for the selected analysis scope. A valid
snapshot has a manifest package name that equals the dependency table key and
a captured package distribution snapshot. The server generates the existing
transport-independent package-documentation result from that retained snapshot
and the parsed manifest used for admission. Publication analysis receives the
complete dependency set from the same stable capture. To keep admission work
linear in the dependency count, one admission captures each valid dependency
distribution once and reuses those prepared snapshots for resource keys,
navigation, and every dependency package-documentation result. The admission
also builds one semantic dependency lookup index for the stable capture and
shares it across every package-documentation analysis. Lookup first matches
the exact package and source selector. An eligible local dependency can then
match the same package at its normalized captured project root. A saved
dependency that imports another captured dependency therefore publishes the
same accepted public declarations without rereading either package from the
host filesystem or recapturing another dependency for each generated result.
If generation succeeds, the dependency documentation index is listed, and its
linked module and declaration resources are available only through exact
`resources/read` requests. If generation fails, only the dependency
documentation status resource is listed and readable. When the retained cause
has a corresponding captured snapshot, its diagnostic source span keeps the
canonical package identity of the package that owns the cause, including
another dependency in the same stable capture. The
[package-documentation specification](package-documentation.md#generation-gates)
defines this diagnostic identity contract and the spanless failure used when
the cause cannot be matched to a captured dependency snapshot. Source resources
are retained in either case.

Source retention and documentation retention have separate identities and
limits. A source snapshot key is the package identity and its own snapshot
digest. Repeating that key does not consume another source slot. A later digest
for the same identity coexists with the earlier snapshot. The server retains at
most 256 source snapshot keys, including the embedded standard-library
snapshot.

A documentation revision key combines the documented source snapshot key with
the complete dependency-context identity available before generation. That
context identity covers the generator contract, stable capture order, and each
captured dependency's package and source selector, project and manifest
availability, exact manifest bytes, and ordered source paths and bytes.
The server retains at most 256 distinct documentation revision keys, including
the embedded standard-library revision. Each distinct combination consumes one
revision slot even when its rendered bytes equal another revision. Repeating
the same combination consumes no additional slot. A changed dependency context
therefore produces a new documentation revision for an unchanged documented
source snapshot without consuming another source slot.

The revision key is a retention and capacity identity, not a published resource
identity. The
[package-documentation result identity](package-documentation.md#result-identity)
still derives from canonical result bytes. Distinct revisions therefore share
the same `veln-doc:` URIs when they produce the same canonical result.

The server checks both capacities from prepared source and revision keys before
it generates package documentation. If one operation would exceed either
limit, the tool returns `resource_capacity`, generates no documentation, admits
none of that operation's new source snapshots or revisions, publishes no new
resources or search candidates, does not change the current revision selection,
and preserves the previous public state. Invalid tool parameters and failures
that prevent a stable source capture admit no new dependency resources.
`definition` and an initial `references` request validate their coordinates
before they admit a newly analyzed capture. Their `invalid_position` failures
therefore preserve the prior workspace, dependency resources, navigation
selection, and cursors. `completion`, `signature_help`, and `rename` still
perform the whole-analysis transition before coordinate or symbol-result
validation. Tool-specific parameter validation that precedes capture, such as
rename replacement-name validation, admits no state. A later
`invalid_position`, empty result, or post-admission rename conflict from one of
those tools does not roll back dependency resources admitted by the
transition. A stable-capture failure or variance-analysis rejection after a
successful dependency analysis preserves the prior package signatures, source
resources, exact reads, search results, navigation selection, and cursors.
Bytes and signatures seen only during the failed capture or rejected analysis
are not published.

Dependency source resources use the canonical `veln-pkg:` URI from the
admitted dependency snapshot virtual-source catalog. Their `name` is the
package-relative source path. Their `title` is
`Veln package source: {identity}: {path}`. Their media type is
`text/x-veln; charset=utf-8`. They have no description. Distribution
membership controls publication, so private and non-exported dependency
sources are readable while test-shaped sources are not listed.

Dependency package-documentation resources use the same `veln-doc:` URI forms,
Markdown media type, renderer-provided names, titles, descriptions, and
allowlisted metadata as the embedded standard-library documentation
projection. A successful dependency result lists only its index resource. A
failed dependency result lists only its status resource. Neither result lists
module or declaration resources eagerly. For each retained source snapshot,
listing selects the revision generated from its most recently admitted stable
dependency capture. A new revision for that snapshot replaces the older
revision in discovery without removing the older revision's exact read routes.
Documentation for source snapshots with different own digests continues to
coexist in discovery.

`resources/read` accepts one exact `uri` plus optional request metadata. A
successful read returns one complete text content entry with the requested
URI, media type, and deterministic text. Language-reference resource text is
Markdown rendered from the checked catalog artifact. Standard-library
package-documentation resource text is Markdown rendered from the retained
embedded `std` package-documentation result. Dependency
package-documentation resource text is Markdown rendered from the retained
canonical package-documentation result selected by the exact URI. The URI may
select the same result for more than one retained dependency-context revision.
Standard-library source resource text is the exact UTF-8 source text captured
from the embedded package snapshot at server startup. Dependency source
resource text is the exact UTF-8 source text retained from the admitted
saved-project capture. The server does not truncate, paginate, normalize,
regenerate resource content, or fall back to dependency filesystem paths
during a session.

Lookup uses exact URI spelling. Unknown, noncanonical, wrong-digest, and
unknown-topic language-reference URIs fail with the MCP resource-not-found
protocol error and structured domain code `resource_not_found`. Unknown
identity, wrong-snapshot, wrong-documentation-digest, unpublished status,
missing module, missing declaration, malformed, and noncanonical
standard-library package-documentation URIs fail with the same protocol error
and structured domain code. Unknown identity, wrong-snapshot,
wrong-documentation-digest, unpublished status, unpublished index, missing
module, missing declaration, malformed, and noncanonical direct-dependency
package-documentation URIs fail with the same protocol error and structured
domain code. Unknown identity, wrong-digest, malformed, noncanonical,
absent-path, and test-shaped `veln-pkg:` URIs fail with the same protocol
error and structured domain code. Rejected `veln-doc:` and `veln-pkg:` URIs
are not normalized and do not fall back to the filesystem. Missing, nullable,
non-string, non-object, or unknown-field read parameters fail with invalid
params.

Admitted dependency source snapshots and documentation revisions remain
available for exact reads until server shutdown.
Workspace refresh, project removal, dependency removal, dependency relocation,
dependency source edits, and a later digest for the same identity do not remove
or mutate an existing admitted snapshot. The resource set is independent of
language-reference tool calls and failed resource requests. Existing resource
URIs, metadata, ordering, and bytes remain stable until server shutdown. If the
embedded standard-library bundle, manifest validation, or virtual-source
catalog construction fails, `veln mcp` startup fails instead of publishing a
partial resource set.

## Documentation Tools

`list_language_topics` accepts an empty object and returns every topic in the
checked language-reference snapshot. Each entry contains the exact snapshot
topic `uri`, `title`, and `summary`. Entries sort by URI UTF-8 bytes and contain
no duplicate URI. The language index and package-documentation resources are
not included. The result is a compact, complete discovery surface: clients can
inspect all titles and summaries, select semantically relevant topics, and
pass only listed URIs to `read_doc` without constructing a URI or depending on
search vocabulary. The returned snapshot and entries remain unchanged until
server shutdown.

`search_docs` searches checked language-reference topics and retained
successful package-documentation catalogs. The input requires `query`, accepts
optional `scope`, and accepts optional integer `limit` from 1 through 50. The
accepted scopes are `language`, `stdlib`, `package`, and `all`. The default
scope is `language`, and the default limit is 10. The query must contain 1
through 256 Unicode scalars before normalization and must contain at least one
non-whitespace scalar after normalization. Unknown fields, `null`, non-object
input, unsupported scopes, non-integer limits, and out-of-range limits fail
with invalid params.

The scope selects the candidate set:

| Scope | Candidate set |
| --- | --- |
| `language` | Checked language-reference topic resources. |
| `stdlib` | Retained successful embedded `std` package-documentation index, module, and declaration resources. |
| `package` | Retained successful non-standard direct-dependency package-documentation index, module, and declaration resources. |
| `all` | The union of `language`, `stdlib`, and `package`. |

Search normalizes searched text and query text to NFC, applies the pinned full
default Unicode case fold used by the portable project contract, trims Unicode
whitespace, and splits query text on Unicode whitespace. The index resource is
not a language search candidate. Status-only package-documentation results,
package source resources, workspace-package documentation, unpublished package
documentation, grammar blocks, example source blocks, doctest code, expected
output, diagnostic text, physical paths, and rendered Markdown decoration are
not search candidates or searched fields.

Search ranks language-topic results by the first matching tier:

| Rank | Match |
| --- | --- |
| 1 | The complete normalized query equals the identifier or title. |
| 2 | The identifier or title starts with the complete normalized query. |
| 3 | Every token occurs in the title or keywords. |
| 4 | Every token occurs in the summary. |
| 5 | Every token occurs in the body. |

A topic matches the first tier whose field set satisfies that tier. Tokens do
not match across different ranks. Equal-rank results sort by resource URI
UTF-8 bytes. One URI appears at most once. A successful search returns the
effective scope and at most the effective limit of results. Each result
contains `uri`, `title`, `summary`, `excerpt`, `prefix_truncated`, and
`suffix_truncated`. The excerpt comes from the first match in the first
matching field for the winning rank, using field order identifier, title,
keywords in catalog order, summary, and body. It preserves original field
text, contains at most 160 Unicode scalars, and keeps the complete
matched-token source span when that span is not longer than 160 scalars. The
truncation flags report whether original field content was omitted before or
after the excerpt. A search with no match succeeds with an empty `results`
array and no cursor.

Package-documentation candidates rank by the first matching tier:

| Rank | Match |
| --- | --- |
| 1 | The complete normalized query equals the package identity, module ID, declaration ID, or rendered title. |
| 2 | The package identity, module ID, declaration ID, or rendered title starts with the complete normalized query. |
| 3 | Every token occurs in the rendered title, package keywords, or the candidate-specific name field. For an index candidate, the name field is the manifest package name. For a module candidate, it is the module name. For a declaration candidate, it is the declaration name. |
| 4 | Every token occurs in the candidate summary or declaration signature. The summary is the manifest package description for an index candidate and the first documentation line for a module or declaration candidate. |
| 5 | Every token occurs in catalog-owned documentation text, constructor documentation, or contract text. |

Package-documentation candidates use the same first matching tier, result
shape, excerpt, truncation-flag, no-match, and no-cursor behavior as language
topic results. For package-documentation results, one exact resource URI
appears at most once. Different retained snapshot or documentation digests
remain distinct. Equal-rank results sort by exact resource URI UTF-8 bytes
across the complete selected scope.

`read_doc` accepts one exact `uri` for the checked language index, checked
language topic resources, or retained package-documentation index, status,
module, and declaration resources. Success returns `uri`, `name`, `title`,
optional `description`, `mimeType`, and the same complete Markdown `text` as
`resources/read`. Hidden package-documentation module and declaration
resources are readable through exact URIs. Missing, nullable, non-string,
non-object, or unknown-field parameters fail with invalid params.
Syntactically valid but unknown, noncanonical, wrong-snapshot,
wrong-documentation-digest, source-resource, unpublished package
documentation, or unknown-topic URIs return an MCP tool result with
`isError: true`, structured code `resource_not_found`, and no partial document
text.

The documentation tool candidate set, result URIs, read metadata, and read
bytes are retained server state. Embedded standard-library candidates exist
after initialization. Successful saved-project dependency admission publishes
dependency package search candidates and reads atomically. Search uses only the
currently selected successful revision for each source snapshot. Selecting a
new successful revision replaces that snapshot's candidates; selecting a
failed revision removes them. Both transitions preserve every earlier exact
read route. A later source digest for the same identity keeps the older
snapshot's selected candidates and reads alongside the new snapshot. A
status-only revision adds only its exact read route. Capacity failures and
stable-capture failures add no package candidates or read routes and preserve
earlier tool results and resources. Workspace refresh and later filesystem
changes do not remove or mutate retained exact reads. Invalid input and
`resource_not_found` failures do not change saved workspace state,
language-reference resource state, or package resource state.

## Workspace Selection

The server resolves its process working directory once as the workspace base.
Client root fields do not change the selection.

| Workspace state | Selected relative roots |
| --- | --- |
| The base contains a regular `veln.toml`. | `.` only. Descendants are not searched. |
| The base has manifests below separate directory branches. | The first manifest directory on each branch, sorted and deduplicated. |
| The base has no manifest below it. | `.` as one anonymous project. |

Implicit discovery does not traverse `.git` or directory symbolic links. An
ordinary `target` directory remains discoverable. Relative roots use `/`
separators. If a selected root cannot be represented as UTF-8, discovery fails
instead of returning a lossy root spelling.

## Selection State

The initial generation is zero. `workspace_projects` observes the current
generation and roots without changing them.

| Event | Result | Stored state |
| --- | --- | --- |
| `refresh_workspace` discovery succeeds | Return the replacement roots and next generation. | Replace all roots and advance the generation by one. |
| `refresh_workspace` discovery fails, including an unrepresentable root spelling | Return an MCP tool result with `isError: true` and structured code `generation_failed`. | Preserve both roots and generation. |

Successful refresh also retires successful dependency-analysis fallback state
for projects absent from the replacement roots. It preserves fallback state for
projects that remain selected. Failed refresh preserves all fallback state.
These transitions do not remove the exact dependency resource reads retained
under the [resource contract](#resources).

Adding, removing, or renaming a manifest has no observable effect until a
successful refresh. `check_project` uses the project kind selected at the last
successful discovery. If a selected manifest root is replaced before analysis,
including replacement with another regular directory at the same path, the
operation reports `snapshot_changed` instead of reclassifying the root. An
anonymous workspace base replacement also reports `snapshot_changed` instead
of consuming bytes from the replacement directory.

## Project Diagnostics

`check_project` analyzes one immutable saved snapshot. It retries capture when
the selected manifest bytes, owned source path set, owned source bytes, or
dependency manifest and source bytes that analysis can read from path, vendor,
mirror, or locally materialized git inputs change during the operation.
Selected manifest-project capture excludes project-local file and directory
symbolic links from the owned source path set and does not read source bytes
through them. A descendant directory that contains a regular `veln.toml` is a
nested package boundary even when that manifest file is not valid UTF-8.
Captured snapshots include those descendant boundary marker bytes. A
descendant `veln.toml` symbolic link is not a nested package boundary.
Successful analysis uses the captured dependency inputs and does not fall back
to reading uncaptured dependency files. If no stable capture is available, the
tool returns a domain failure with code `snapshot_changed` and no partial
diagnostics. Platforms without handle-relative no-follow saved snapshot
capture fail closed with `snapshot_changed`.

Project selection follows the current workspace selection. An explicit
manifest project must name one selected root and must omit `source`.
If exactly one manifest project is selected, omitting `project` selects that
project. If multiple manifest projects are selected, omitting `project` returns
`project_ambiguous` with the sorted relative roots. An anonymous workspace
requires `project: "."` and exactly one accepted regular `.veln` `source`;
only that file is analyzed. Manifest files added after the last successful
discovery and companion-shaped source names do not expand an anonymous
analysis beyond the requested file. Anonymous requests that omit either the
explicit project or the source return `source_required`.

Tool paths are workspace-relative `/` paths. Absolute paths, paths that escape
the workspace, missing paths, non-regular source paths, non-`.veln` sources,
and source paths that traverse symbolic links return `invalid_path`.
An explicit project outside the selected roots returns `project_not_selected`.
A selected manifest project combined with `source` returns `invalid_query`.

Successful `check_project` results set `isError: false`, even when language
diagnostics have severity `error`. The result includes `schema_version`,
diagnostics using compiler-owned diagnostic identifiers, severities, one-based
Unicode-scalar ranges, related notes, and structured details, plus summary
counts and analysis metadata. The metadata uses `mode: "project"` with
`project_wide: true` for selected manifest-project analysis, and
`mode: "single_file"` with `project_wide: false` and `source` for anonymous
single-file analysis. MCP diagnostic conversion preserves the common
diagnostic contract routed by [diagnostics-json.md](diagnostics-json.md),
including span-less `toolchain.invalid_symbol_case` entries with diagnostic
kind `toolchain` and details for `provider`, `name`, `name_class`, and
`required_initial`.
Nested assignment incompatibilities preserve the ordered related-note `path`,
`comparison_direction`, and any source declaration `span`. The path uses the
same closed segment variants as the common diagnostic contract. A declaration
span is absent for inferred and source-less expectations. When an
`expected_type_origin` note is also present, it remains a separate note after
the nested incompatibility context.
For a project containing a module immutable value, `check_project` preserves
finite-data initializer, annotation-visibility, imported-lookup,
package-wide dependency-cycle, and non-callable-use diagnostics from shared
semantic analysis. Accepted module values add no diagnostic.
Imported-lookup ambiguity related entries preserve the candidate kind,
resolved package and module, explanatory message, and import span.
For `type.variant_refinement_unknown`, `check_project` preserves the closed
`base_type` and `variant` details. Its related entries preserve
`resolved_identity` for the resolved ADT and each visible variant, and
`variant` for each visible-variant entry. Source-backed entries also preserve
their declaration spans; source-less entries do not invent spans.
When analysis returns `type.variant_refinement_private`, or a `type.mismatch`
whose nested comparison identifies an incompatible named-generic argument,
function input, variadic element, function result, or effect set,
`check_project` returns the diagnostic but does not admit the captured
dependency snapshot.
Previously retained dependency source, package-documentation, search, and
exact-read state remains unchanged. When the same selected project or
single-file analysis scope already has a successful whole captured navigation
state, `definition`, `completion`, `signature_help`, `references`, and `rename`
continue to use that state after the variance rejection. The retained state
contains the successful workspace files and their admitted dependency layer.
Navigation does not add the current rejected workspace files as overlays,
including when the rejected manifest selects a different dependency source.
It therefore exposes neither workspace declarations and signatures nor
dependency declarations and signatures that exist only in the rejected
analysis. A later successful whole-analysis request replaces the retained whole
state with the newly analyzed state. Stable-capture failure preserves the same
state.
The rejected snapshot contributes no package signature, source resource, or
search result. Other language diagnostics do not imply this atomic admission
rule and can still produce a coherent diagnostic-bearing snapshot.
Each saved-navigation request applies the same atomic analysis acceptance rule
to its stable capture. A `definition`, `completion`, `signature_help`,
`references`, or `rename` request that first encounters a rejected revision
therefore selects the prior successful state without making the rejected
source, documentation, search candidate, or signature observable. Coordinate
validation for definition and initial references uses that accepted source
after a rejection. After a successful analysis of a changed capture, it uses
the new captured source and admits that capture only when the coordinate is
valid.
Completion, signature-help, and rename instead admit a successful changed
capture before their coordinate or result validation. A later successful
saved-navigation request can admit a new coherent revision without an
intervening `check_project` request.
If the selected analysis scope has no retained successful state, navigation
after a rejection omits both the captured workspace files and captured
dependencies. At most 256 project or single-file scope states retain successful
whole navigation or a rejection outcome. Each admitted successful analysis or
recorded rejection makes its scope the newest retained scope. When another
scope exceeds the limit, the oldest scope no longer supplies successful
fallback after a later rejection. An evicted or otherwise unknown scope remains
non-publishing after the history has saturated until a successful whole-analysis
request admits that scope.
Scope eviction does not remove admitted dependency resource reads.
The server retains at most 256 exact fixed-size rejected-revision identities.
After that set saturates, an unknown dependency revision remains non-publishing
until a successful whole-analysis request explicitly admits that revision.
Revision tracking does not retain manifest or source payloads.
If dependency resource admission exceeds the retained source-snapshot or
documentation-revision capacity after analysis succeeds, the whole-analysis
request returns `resource_capacity` and publishes no partial workspace,
dependency, diagnostic, summary, or analysis state.

## Saved Workspace Navigation

`definition`, `completion`, `signature_help`, and `references` read a saved
workspace-relative regular `.veln` source at positive JSON integer `line` and
`column` coordinates.
Decimal or exponent JSON spellings that denote an integer address the same
position as the plain integer. A selected manifest project's captured owned
source uses project scope; another accepted source uses anonymous single-file
scope. A source below an unselected descendant manifest is not analyzed as
part of the outer project.

Saved definition, references, and rename project the shared
[explicit import alias identity](editor-support.md#explicit-import-alias-navigation).
The alias declaration and qualifiers select the module-local alias, while an
alias-qualified member leaf selects the target member. Invalid and recovered
aliases return empty navigation results. Reordering saved sources that share a
module identity does not change the shared selections, location sets, rename
edits, or rename-conflict details. A unique or ambiguous exact written import
path blocks fallback to a same-spelled alias only for a selected path that
matches that exact prefix. A shorter alias-qualified path with the same first
segment continues to select the alias and its target member, independent of
source occurrence order. For an ambiguous exact path, definition is `null`,
references are empty, and rename edits are empty at both the qualifier and
member leaf, even when the alias's module has a matching member. An unrelated
parse error in the same source does not remove a
parse-clean alias, its qualifiers, or the target member reached through them.
It also does not make an invalid-cased alias or qualifier eligible for normal
or recovery navigation. MCP preserves the shared source and token order when
it projects locations and conflict provenance. The checked
[`explicit-import-alias-navigation`](../../examples/specification/mcp/explicit-import-alias-navigation/)
transcript covers alias and member destinations, exact written-path
precedence, ambiguous exact-path qualifier and member blocking, navigation
beside an unrelated parse error, invalid-alias exclusion with and without an
unrelated parse error, recovered-import rename, reference sets, exact edit
sets, stable failure details, contextual aliases, and edit-free rename
rejection for another import and for the selected alias's own target path. Its
paired LSP transcript checks the same destinations, edits, and failures through
the LSP projection.
Shared-language-service tests check the source-reordering invariant before
either adapter projects the result.

Saved definition, references, and rename also project the package-aware module
immutable-value identity specified by
[Editor Support](editor-support.md#module-immutable-value-navigation). A
workspace declaration or a direct, qualified, or explicit-import-alias
reference selects the same identity. Definition returns the workspace
declaration. An eligible public reference to a retained direct dependency
returns its immutable `veln-pkg:` declaration. References return the shared
workspace occurrence set and cover only each value name. With
`include_declaration: true`, they add the workspace declaration or retained
dependency declaration once. The result uses the common location sort,
deduplication, pagination, and captured-cursor behavior. Rename edits a
workspace declaration and its linked workspace references, while a
package-backed selection returns no edits.

All three tools consume the shared selection and identity before MCP projects
it. The qualified-leaf selection, retained-dependency and standard-library
bare-export conflicts, package-owner isolation, and declaring-module
precedence specified by Editor Support therefore have the same outcome through
these tools. A shared conflict
becomes the `rename.conflict` result specified below, including the
package-backed conflicting declaration when one caused the failure.
A public module value in an exported standard-library source supports
definition through the same direct, qualified, and explicit-alias import
selections. Definition returns its immutable `veln-pkg:` declaration.
References return the ordinary successful empty result and create no cursor;
rename returns no edits because the declaration is package-backed. Invalid and
unresolved selections likewise do not acquire a module-value reference
identity. Selecting either an invalid module-value declaration or one of its
unresolved occurrences returns the ordinary successful empty reference result
and creates no cursor. A stable-capture failure publishes no partial locations
or cursor and preserves saved workspace state, resources, prior results, and
existing cursors. Other initial-request failures follow the saved-navigation
admission and state rules below.
The checked
[`module-value-navigation`](../../examples/specification/mcp/module-value-navigation/)
and
[`module-value-rename`](../../examples/specification/mcp/module-value-rename/),
[`module-value-references`](../../examples/specification/mcp/module-value-references/),
[`module-value-workspace-state`](../../examples/specification/mcp/module-value-workspace-state/),
[`module-value-resource-state`](../../examples/specification/mcp/module-value-resource-state/),
and
[`module-value-dependency-navigation`](../../examples/specification/mcp/module-value-dependency-navigation/)
and
[`module-value-dependency-rename`](../../examples/specification/mcp/module-value-dependency-rename/)
and
[`module-value-dependency-reference-state`](../../examples/specification/mcp/module-value-dependency-reference-state/)
and
[`module-value-dependency-resource-state`](../../examples/specification/mcp/module-value-dependency-resource-state/)
transcripts cover workspace and package definitions, exact workspace and
dependency reference locations, pagination with declaration exclusion and
inclusion, exact workspace rename edits, edit-free package rename, one-based
ranges, and workspace and resource state preservation across those requests.
Focused adapter tests cover same-spelled function and lexical-binding isolation,
plus invalid declarations and occurrences, unresolved selections, and
standard-library module-value definition with empty references.

For an eligible public workspace effect, `definition` and `references` accept
selection at the declaration, a bare same-module occurrence, or the
effect-name leaf of a qualified occurrence reached through one parse-clean,
unambiguous workspace import. The import may spell the full module path or use
a unique implicit leaf alias. An exact full written import path takes
precedence over a colliding implicit leaf alias. `definition` returns the
public effect declaration. The reference result combines bare references in
the declaring module with qualified references in the importing module, and
every occurrence range covers only the effect-name leaf. Private effects,
ambiguous or recovered imports, dependency-package and standard-library
effects, effect operations, handlers, generic effect parameters, and rename
remain outside this behavior.
The MCP adapter preserves the existing positive one-based Unicode-scalar
coordinates, declaration-inclusion option, deterministic location ordering,
pagination, stable saved-project capture, and failure behavior for this
reference set. In particular, a capture or lookup failure does not publish a
partial page or replace previously retained state. Executable evidence is
`examples/specification/mcp/references-workspace-imported-effect`.

A definition result is either `{"definition": location|null}` or a failure.
A location has `uri` and a half-open `range` with one-based line and
Unicode-scalar column positions. Workspace locations use canonical `file:`
URIs. Eligible package locations use same-snapshot `veln-pkg:` URIs and may
include `packageDocumentationUri` for the retained declaration Markdown. The
documentation URI comes from the revision associated with the same stable
dependency capture that built the navigation snapshot. An older revision for
the same package source snapshot is never selected merely because its exact
read remains retained.
Invalid paths return `invalid_path`; invalid coordinates return
`invalid_position`; stable-capture exhaustion returns `snapshot_changed`;
capacity exhaustion returns `resource_capacity`. These failures include
`code`, `message`, and object `details`. Unsupported or valid-but-empty
selections succeed with `definition: null`.
After variance rejection selects a prior successful workspace state, all five
navigation tools validate the requested coordinates against the source bytes
in that retained state. A coordinate that exists only in the rejected source
returns `invalid_position`; a coordinate that remains valid only in the
retained source continues to address the retained navigation result. When no
successful state exists, the omitted workspace remains a valid-but-empty
selection rather than making rejected bytes addressable.
The invalid-coordinate failure creates no reference cursor and does not consume
an existing cursor. A later request for an earlier valid saved selection reads
the same retained snapshot and produces the same navigation result.

Saved definition, references, and rename use cleanup-region lexical scopes
from the shared language service. Each direct conditional body has its own
binding scope: references and rename edits for a branch local stay within that
body, including its registered deferred computations. A later `else if`
condition, sibling body, or following expression resolves enclosing bindings
instead. A local binding is selectable from a nested `begin` or block `defer`
body only while its scope contains that occurrence.
These boundaries apply when `begin` appears in a call argument, list element,
or record field value. References from either deferred form keep the
registration-point binding identity after a later `let` shadows its name, as
specified by [name resolution](name-resolution.md#value-calls-and-shadowing).
A short `defer Expr` does not open an additional `end`-delimited navigation
scope or absorb following body lines. Its operand references and rename edits
use the same shared identity rules as
[editor navigation](editor-support.md#lsp-navigation-formatting-and-rename).
A `let`
binding starts after its complete initializer, including a multiline `begin`,
so a same-spelled call inside the initializer can select an earlier function
identity. The same rules apply to a `begin` used as a handler operation clause
expression. MCP returns the resulting locations in its existing one-based
Unicode-scalar coordinate model. The same scope boundaries drive rename
conflict prediction: renaming a cleanup-body local binding to a visible
enclosing function parameter returns `rename.conflict` and no edits. Equal
names in disjoint sibling `begin` scopes do not conflict, so that rename
succeeds and returns only the selected binding's edits.
An unterminated `begin` or block `defer` cannot absorb a following top-level
declaration into its navigation scope. The following declaration's parameters
and locals keep their own definition, reference, and rename identity. MCP
inherits this recovery boundary from the shared language-service snapshot, as
does the LSP adapter.

The supported definition set includes valid workspace explicit import aliases,
workspace functions, module immutable values, types,
constructors, handler context and operation-clause parameters, exact
test-companion private-function access, and unique class-compatible invalid
source recovery records. Eligible direct-dependency selections include public
functions, module immutable values, types, constructors, schemas, handlers,
and public function aliases. Embedded `std` supports the same package
selections, including public module immutable values for definition. Exported
direct-dependency public type aliases are eligible when their target resolves
to a type in that retained dependency.
Invalid-cased package records, private or non-exported package declarations,
mismatched imports, unsupported symbols, and package module segments return an
empty definition. A public constructor selected through a visible type alias
returns the constructor declaration, not the alias declaration. Definition
exposes a recovery record's retained source range.

Valid singleton and union variant refinements use the
[shared navigation contract](editor-support.md#shared-variant-refinement-navigation).
MCP supplies and returns positive one-based Unicode-scalar coordinates and does
not resolve a second refinement identity. Definition projects the shared
declaration. References project the shared deterministic locations and apply
`include_declaration` and pagination. Rename projects eligible workspace
locations to MCP edits without making retained package source editable. A valid
position whose refinement has no shared identity returns `definition: null`,
an empty reference list, or an empty edit list. Invalid paths, positions,
captures, and pagination retain the failure and state-preservation rules of the
corresponding MCP tool.

For an unknown, non-constructor, or wrong-owner final segment, MCP projects the
shared workspace-base recovery. A written workspace ADT or workspace alias has
definition, references, and rename results for that base only. A workspace
alias may terminate at a dependency or standard-library ADT. A written
dependency, standard-library, package-backed, or source-less base and every
invalid final segment return the ordinary empty result. Invalid arity,
arguments, terminal ADT identity, canonical union arguments, visibility, or
same-owner uniqueness also prevents recovery.

A failed request after an invalid-final recovery preserves the exact saved
selection, prior tool result, complete retained dependency-resource metadata
and contents, and every existing references cursor. Continuing a cursor after
the failure returns the next page from its original captured result. The
failed request admits no new dependency resource.

The checked `adt-variant-refinement-navigation` MCP case asserts the exact
ordered constructor references and rename edits across direct and
alias-qualified refinements. It also asserts alias-base definition and rename
edits without target-ADT or constructor edits, exclusion of a same-spelled
constructor from another ADT, and empty results for an invalid mixed-ADT union.
The checked `adt-variant-refinement-invalid-final-recovery` case asserts
workspace-alias base recovery through definition, paginated references, and
rename. It also asserts cursor continuation and unchanged saved results and
listed dependency-resource metadata, source bytes, and linked
package-documentation index, module, and declaration bytes after a failed
request. The case also asserts empty final selection and the empty direct
dependency, package-alias, and standard-library written-base boundaries. Its
`check_project` request fixes the unknown-final details and source-backed
related-entry projection.

### Source presentation

`completion` returns context-sensitive source candidates in an `items` array.
For call-site declarations it returns a `callsite` item with kind `modifier`
only at the terminal modifier position of an eligible source-function header
that does not already contain the modifier. In a call-site-aware source
function body, including an empty body insertion line, it instead returns a
`callsite` item with kind `builtin_local` and identifies its `SourceLocation`
type in `detail`. It returns no built-in candidate in a contract, ordinary
function, test, handler clause, declaration header, or top-level context.
For a header with a trailing comment, the position immediately before the `#`
marker is the terminal modifier position. Positions inside the comment,
including the end of the comment line, return no modifier candidate.

Immediately after a valid explicit import alias and `::`, `completion` returns
the public navigable members of the resolved target module. Each item contains
the member `label`, declaration `kind`, and human-readable `detail`. It also
contains the written local `qualifier`, the target `module`, and `package` as
either a direct-dependency identity or `null` for workspace provenance. Items
sort by label and declaration kind. Same-spelled aliases in different
importing modules retain their distinct targets. A colliding, invalid-cased,
or syntax-recovered alias returns an empty item array. This completion surface
does not expose private members or add a declaration kind that navigation does
not already support.

`signature_help` returns either `signature: null` or one signature object. The
object contains the canonical source declaration `label`, source-parameter
labels, and zero-based `activeParameter`. A call-site-aware declaration's label
ends with `callsite` after any effects clause. The hidden context does not add
a parameter or change active-parameter counting. Generic ADT names and
function types keep their ordinary source presentation in the declaration and
parameter labels. Inferred source-ADT parameter classifications and function
input or result variance do not add modifiers or replace a written type name.
Public workspace function
aliases resolve to the target declaration before rendering the signature. A
position inside a function declaration header returns `signature: null`.
Grouping parentheses inside a call argument do not hide the enclosing call's
signature. Bare ordinary calls and qualified source-function calls resolve to
their declarations, including a qualified function named `handle`. The bare
`handle (expression) with handler()` operator is not a source-function call and
returns `signature: null` at its grouping parenthesis.

Both tools use the saved-source capture and positive one-based Unicode-scalar
coordinate contract. Invalid paths return `invalid_path`, and invalid
coordinates return `invalid_position`. A failed completion or signature-help
request does not prevent a later request for the same saved source from
succeeding and does not consume an existing references cursor. These tools do
not create a references cursor. Stable-capture exhaustion returns
`snapshot_changed`.

The implementation applies an internal structural-work budget before it uses
the recursive parser for mutable-source presentation. That budget is a safety
mechanism, not an MCP compatibility value, and clients must not rely on an
exact nesting or operator-count cutoff. When a source exceeds the current
budget, parse-derived completion items may be omitted and signature help that
requires saved-navigation resolution may be `null`. Those outcomes are
successful tool results. They do not end the MCP session or change workspace
selection. A later workspace request and a presentation request for another
saved source continue to use the same server state.

Completion and signature help admit their successful whole captured state
before rendering a result. If dependency-resource admission exceeds capacity,
the request returns `resource_capacity` without publishing a partial workspace,
dependency, source, or documentation state. Successful admission can add
published dependency resources even when rendering returns an empty result or
`invalid_position`. Those outcomes preserve workspace roots and generation,
published diagnostics, prior tool results, and reference cursors. A separately
requested successful workspace refresh still follows the
[selection-state contract](#selection-state) and invalidates cursors.

### Rename

`rename` computes edits for one saved workspace symbol. It does not apply the
edits. The replacement contains at most 256 Unicode scalars so repeated result
text stays bounded. It is one ASCII identifier: its first character is an
ASCII letter or `_`, and each remaining character is an ASCII letter, digit,
or `_`. Reserved words pass this lexical check. A malformed non-empty name
returns `rename.invalid_name` with exactly `details: {requested_name}`. An
empty name is rejected by the input schema.

The supported symbol set contains valid explicit import aliases, workspace
types, type aliases, module immutable values,
constructors, functions, function aliases, test declarations, exact-companion
private functions, value bindings, handler context parameters, and handler
operation-clause parameters. It also contains the unambiguous recovery
records for those identities. A type or constructor replacement must start
with an ASCII uppercase letter. A function or value-binding replacement must
start with an ASCII lowercase letter. Recovery records retain their symbol
class. A class mismatch returns `rename.invalid_case` with exactly
`symbol_class`, `requested_name`, and `required_initial` in `details`.

An explicit import alias replacement uses the module-name casing class and
must start with an ASCII lowercase letter. Its edits contain the alias
declaration and qualifier occurrences in the owning module only. The written
target, member leaves, and same-spelled aliases in other modules are excluded.
The reserved replacement `prelude` returns `rename.reserved` with
`symbol_class` and `requested_name`. A collision with another qualifier or
exact path in the owning import namespace returns `rename.conflict`. Exact
paths include every spelling accepted by
[import resolution](name-resolution.md#explicit-import-aliases), including the
selected alias declaration's own written target; that collision reports the
target's final path segment as the conflicting declaration. Neither failure
contains edits. Renaming a member reached through an alias continues to use
the member identity and edits member leaves without editing alias tokens.

A workspace type alias keeps a rename identity separate from its target type
and from same-spelled type declarations. Its edits include type positions that
resolve to that alias. They also include an alias used as the qualifier of a
constructor that resolves through the alias, including a module-qualified
alias. An alias qualifier followed by a missing or non-constructor member does
not ordinarily select the alias for rename. The invalid-final
variant-refinement recovery above is the exception: it selects an eligible
workspace alias base without selecting the final segment. At each type use or
constructor qualifier, the complete visible type namespace must contain exactly
one candidate, and that candidate must be the workspace alias. A collision with
a visible workspace, direct-dependency, or standard-library type or type alias
makes that occurrence unselectable and excludes it from edits. The alias
declaration and other unambiguous occurrences remain selectable. A qualified
alias target must resolve through an import in the alias declaration's source;
textual agreement with an unimported module does not link an alias-qualified
constructor. A workspace function alias similarly keeps an identity separate
from its target function: its declaration and calls that resolve through the
alias are edits, while direct target calls are not.

A successful result is `{"edits": [...]}`. Each edit contains only a canonical
workspace `file:` URI, a one-based Unicode-scalar half-open range, and
`new_text`. The result contains the workspace declaration and all linked
workspace references. Exact duplicate locations appear once. Edits sort by URI
UTF-8 bytes, then numeric start line, start column, end line, and end column.
Replacing a symbol with its current name returns the same complete location
set. Project capture can return edits from any saved source owned by that
selected project. Anonymous capture returns edits only from the requested
source.

A valid selection that is not an unambiguous supported workspace symbol
succeeds with an empty edit array. This includes schemas, effects, handlers,
effect operations, module segments, package-backed occurrences, unsupported
roles, and ambiguous recovery records. Rename does not reinterpret such a
selection as a different symbol class.

A predictable namespace or lexical collision returns `rename.conflict`. Its
closed details object contains `symbol_class`, `requested_name`, the
`conflicting_declaration` location, and `affected_scope`. A module scope is
`{kind:"module", name}`. A lexical scope is
`{kind:"lexical", file, start_offset, end_offset}`; its offsets are zero-based
UTF-8 byte offsets into the saved workspace source and its end is exclusive.
A workspace conflict location uses a canonical `file:` URI. A direct-dependency
or standard-library conflict location retains the canonical `veln-pkg:` URI
from the shared language service without publishing that package resource.
Invalid paths return exactly empty `details`. Invalid positions return exactly
`details: {source,line,column}`. Exhausted stable capture returns
`snapshot_changed` with exactly empty `details`. No failure contains edits.

Rename admits its successful whole captured state before computing edits. If
dependency-resource admission exceeds capacity, it returns `resource_capacity`
without publishing any part of the attempted workspace or dependency state.
Successful admission can add published dependency resources even when rename
returns an empty selection, `invalid_position`, or `rename.conflict`.
`rename.invalid_name` is validated before capture and admits no state. Those
outcomes preserve filesystem bytes, workspace roots and generation, published
diagnostics, prior tool results, and reference cursors. Rename neither creates
nor consumes a cursor. A later definition or references request observes the
admitted saved workspace unless the client separately changes the files.

An initial `references` request requires `source`, `line`, and `column`.
It may set boolean `include_declaration` (default `false`) and `page_size`
(integer default `100`, minimum `1`, maximum `1000`). Scope is derived from
source capture; it is not an input field. A continuation request contains only
a non-empty `cursor`.
The result is either `references`, a `scope` object, and optional
`next_cursor`, or the same failure object as definition. The scope is
`{mode:"project", generation, project, project_wide:true}` for selected
projects, or `{mode:"single_file", generation, project, source,
project_wide:false}` for anonymous source scope. The reference locations have
`uri` and half-open `range`; pages sort by URI UTF-8 bytes and numeric
start line, start column, end line, and end column. A nonfinal page contains
exactly `page_size` locations and `next_cursor`; the final page omits it.

Supported reference identities are valid workspace explicit import aliases,
workspace effects, effect operations, workspace, retained direct-dependency,
and retained standard-library handlers, schemas, eligible workspace,
direct-dependency, and standard-library schema aliases, functions, types,
constructors, workspace and retained direct-dependency module immutable values,
value bindings, handler context parameters, and handler operation-clause
parameters. Standard-library module immutable values remain unsupported and
return the ordinary successful empty result.

### Recovery References

When a position selects one unique class-compatible invalid-cased workspace
identity, `references` returns the linked workspace locations retained by the
shared language service. The supported recovery identities are:

- types and constructors;
- functions and tests;
- function parameters and result bindings;
- local bindings, pattern bindings, and `satisfy` candidate bindings;
- handler context parameters and handler operation-clause parameters.

Selecting the retained invalid declaration or any linked reference returns the
same reference set. The locations stay inside the captured project or anonymous
single-file scope. They use canonical saved-workspace `file:` URIs and
one-based Unicode-scalar half-open ranges. `include_declaration: false` omits
the retained declaration, including when that leaves an empty successful
result. `include_declaration: true` adds it exactly once before the ordinary
sort and pagination steps.

Ambiguous, class-incompatible, shadowed, qualified, initializer-local, and
out-of-scope recovery candidates remain unsupported selections. Text-only and
unrelated occurrences do not enter a valid recovery identity's result. An
invalid module identity, package record, or symbol class without a shared
recovery identity also remains unsupported. These cases return the ordinary
successful empty result and do not reinterpret the selection as another
identity. Capture, position, path, cursor, refresh, and resource-capacity
failures retain the general state-preservation and failure-atomicity rules of
saved workspace navigation.

A workspace effect result contains bare effect rows on functions, tests,
handlers, and function types, handler `for` targets, and
`perform Effect::operation(...)` qualifiers from every saved source that
declares the selected effect's module. For a public effect reached through one
parse-clean, unambiguous workspace import, the same result also contains
qualified occurrences through that import in the importing module. The
written import can use the full module path or a unique implicit leaf alias.
An exact full written import path takes precedence over a colliding implicit
leaf alias. Each qualified range covers only the effect-name leaf. The
operation leaf keeps its separate effect-operation identity.
The qualifier forms include structurally complete occurrences in function
contracts, hole `satisfy` predicates, schema field `where` predicates, and
schema validation predicates. Recovery of another predicate token does not
remove a structurally complete qualifier. A qualifier also remains available
when its operation path and closing `)` are present but its argument list needs
recovery. A missing operation path, opening `(`, or closing `)` excludes that
qualifier.
Effect lookup requires one valid-cased, unrecovered workspace declaration for
the module and name. Valid occurrences in a saved source remain available when
an unrelated construct in that source has a parse error. Private effects
reached through an import, ambiguous or recovered workspace imports,
dependency-package and standard-library effects, generic effect parameters,
duplicate declarations, invalid casing, unresolved names, recovered effect
rows, handler targets whose effect path requires recovery, incomplete
`perform` qualifiers, other modules, and other symbol classes do not enter the
result. Recovering a missing handler `for` separator does not by itself exclude
a structurally complete bare or qualified target; the target remains in its
effect reference set while the saved source retains the separator diagnostic.

A workspace effect-operation result contains each complete
`perform Effect::operation(arguments)` operation-name leaf from saved sources
that declare the selected operation's module. If the owning effect is public,
the result also contains complete
`perform module::Effect::operation(arguments)` operation-name leaves reached
through one parse-clean, unambiguous workspace import. The written qualifier
can use the full module path or its unique implicit leaf alias. An exact full
path takes precedence over a colliding implicit leaf alias. The result also
contains each structurally complete matching operation-clause heading in a
parse-clean same-module handler whose bare `for` target resolves to the
owning effect.
The declaration, each leaf, and each included heading select the same module,
owning-effect, and operation identity. Every location covers only the
operation-name token. A `definition` request at any of those forms returns the
owning effect-operation declaration. `include_declaration` adds that
declaration before sorting and pagination.

Effect-operation lookup requires one unrecovered owning effect declaration and
one unrecovered operation declaration for the module, effect, and operation
names. An imported operation additionally requires an explicit workspace
import that resolves to the public owning effect; equal spelling does not infer
an operation identity. Duplicate declarations, ambiguous or recovered imports,
package-backed and standard-library declarations, unresolved or
generic-effect-qualified paths, invalid-cased names, and incomplete, recovered,
or additionally qualified operation paths return a successful empty result. An
operation leaf whose argument list requires syntax recovery is excluded even
when its adjacent effect qualifier remains eligible. A clause heading is
excluded when its handler declaration is duplicate or recovered, its heading
is duplicate or recovered, or its `for` target is qualified, imported,
package-backed, unresolved, or ambiguous. Unknown operation names and equal
spelling in another effect, module, symbol class, comment, or string are
excluded. Clause parameters and bodies keep their separate binding and
navigation behavior. The adjacent effect qualifier remains part of its
separate effect reference set. Failures preserve captured navigation state,
retained resources, and existing cursors under the general references failure
contract.

A handler result contains each complete bare handler name in a short
`handle Body with handler(arguments)` expression and in every entry of a
terminated expression-body or block-body handler list. The application must
come from a saved source that declares the selected workspace handler's
module. Handler arguments and both terminated body forms retain their ordinary
nested navigation behavior. A public workspace or retained
direct-dependency handler also has complete qualified handler-name leaves
reached through one parse-clean, unambiguous import. A workspace qualifier can
use the full module path or its unique implicit leaf alias. An explicitly
aliased workspace import still permits the full module path, but neither the
written alias nor the module's leaf name becomes an implicit qualifier. A
retained direct-dependency qualifier can use the full module path or its unique
import alias: the written alias when one is declared, otherwise the implicit
leaf alias. An exact full path takes precedence over a colliding alias. A
dependency application selects only a public, valid-cased handler in an
exported module of that exact retained direct dependency. The package revision,
module, declaration, and selected project remain part of the identity. Each
location covers only the handler-name token.

A `definition` request at an eligible application returns the workspace
declaration or the canonical retained `veln-pkg:` declaration. References
contain only matching applications from the selected saved project. For
project scope, `include_declaration` adds that declaration exactly once before
sorting and pagination. A single-file request does not add a package
declaration.

Handler definition and reference lookup require one unrecovered declaration
for the complete owner identity. Private, non-exported, invalid-cased,
duplicate, or recovered dependency declarations, ambiguous or recovered
imports, transitive-dependency declarations, unresolved, incomplete,
recovered, and wrong-kind paths return a successful empty result. A
wrong-kind handler-name leaf does not fall back to the
definition or references of the value, type, or other symbol named by that
path. Equal spelling in another module or symbol class is excluded. An
unrelated parse error does not remove a complete parse-clean occurrence.
Imports that repeat the same dependency package and module are ambiguous even
when they use different explicit aliases. None of their full paths or aliases
grants handler navigation. A syntax-recovered dependency import does not make
a separate parse-clean import for that package and module ambiguous. The
parse-clean import can still grant handler navigation.

Declaration uniqueness includes handlers from non-exported dependency source
files. An otherwise eligible exported handler therefore returns an empty
result when a non-exported source in the same retained package declares the
same module and handler name.

Standard-library handler selection is a separate supported surface. It accepts
one public, valid-cased, unrecovered handler declaration in an exported module
of the retained embedded `std` snapshot. A complete qualified application
reaches that declaration through one parse-clean, unambiguous `std` import by
using the standard-library-relative module path, the canonical `std::`-qualified
module path, or its unique import alias. The import can spell the same module
with or without the `std::` prefix. All three application spellings select one
package and module identity. An exact module path wins over a colliding alias.
Selecting any matching complete application in the saved project returns the
canonical `veln-pkg:` declaration as its definition and the deterministic set
of matching application locations in that project as its references. Each
returned range covers only the handler name.
Applications in retained standard-library source or another saved project do
not enter that reference set. Comments and strings do not enter it either,
including when their text has the same application spelling.
Equal module and handler names in a direct dependency or the workspace remain
separate owners and do not replace the selected `std` declaration or enter its
reference set. The definition and optional package declaration preserve the
exact retained standard-library revision's canonical `veln-pkg:` identity.
Servers retaining different standard-library source revisions therefore
project distinct standard-library URIs while unchanged dependency and
workspace owners keep their identities. An exact source-resource read succeeds
only on the server that retains the selected revision; it does not normalize or
fall back to another revision or a package build path.

For project scope, `include_declaration: true` adds that package declaration
exactly once before sorting and pagination; false omits it. Single-file and
anonymous requests omit the package declaration. The checked
standard-library guards reject a private, non-exported, invalid-cased,
duplicate, or recovered handler declaration. Repeated parse-clean imports of
the same `std` module are ambiguous and grant no route, including when one
import uses the relative module spelling and another uses the canonical
`std::`-qualified spelling. A standard-library import alias grants no route
when the same qualifier is also the implicit leaf alias or written explicit
alias of a parse-clean workspace import. Selecting an application through that
colliding qualifier returns the existing empty definition or reference result;
the exact standard-library module path remains a separate route. A recovered
import grants no route, but it does not make a separate parse-clean import
ambiguous. A parse-clean exact imported module route owns its qualifier before
handler eligibility is considered. If that exact route is duplicate,
ambiguous, or does not provide the selected handler, lookup returns the empty
result instead of falling back to an unrelated workspace, dependency, or
standard-library alias with the same spelling. Likewise, several parse-clean
package imports that claim one alias remain ambiguous even when only one route
could provide an eligible handler.
A recovered exact-path import does not block a separate parse-clean unique
alias. These rejections return the existing empty definition or reference
result.
Transitive-package, mismatched-package, unresolved, incomplete, additionally
qualified, test-only, and wrong-kind standard-library handler inputs keep
their existing successful definition and reference results. A valid
direct-dependency handler selected through the mismatched package keeps that
package's result; the other rejected inputs return the successful empty result.
Processing any such input leaves an unrelated valid standard-library handler's
definition, references, canonical `veln-pkg:` URI, and source ranges unchanged.

Capture, lookup, position, and pagination failures publish no partial handler
locations and preserve the saved workspace, retained resources, prior results,
and existing cursors under the general references failure contract.

Schema
references include direct fields, `decode`, `encode`, runtime validation,
`Repeat`, array
payloads, and resolved composition leaves. Workspace aliases have a separate
identity from their target and are eligible only when the direct target is a
public workspace schema; alias chains and package targets are ineligible.
Package schema aliases are eligible only in exported retained direct-dependency
or standard-library modules when every finite acyclic hop resolves through a
public alias and the terminal hop is an exported public schema in the same
retained package. The alias identity remains separate from its target and from
same-spelled aliases in other package origins. An eligible alias in the
standard-library `prelude` module is also selectable by its bare name in
composition, `decode`, `encode`, and runtime-validation leaves, or by an explicit `prelude::`
qualifier when `prelude` does not resolve as a written import. An exact
workspace or package import named `prelude` instead selects that import's
schema-alias identity across direct, `Repeat`, array, `decode`, `encode`, and
runtime-validation leaves. A collision between exact workspace and package imports returns a
successful empty reference result and does not fall back to the standard
library, regardless of import order. A parse-clean written import named
`prelude` participates in this precedence even though analysis reports
`name.reserved`; syntax-recovered imports do not participate. For a bare name,
a same-named local schema, schema alias, type, or type alias blocks implicit
prelude fallback in composition. In `decode`, `encode`, and runtime validation,
a local schema or schema alias blocks fallback while a local type or
type alias does not. A syntax-recovered local schema alias with no target also
blocks bare fallback in every leaf. A local declaration does not block the
explicit qualifier.

Bare schema names resolve in their declaring module. A full written import path
takes precedence over a colliding implicit leaf alias; an implicit leaf alias
resolves only when exactly one workspace or package import provides it.
Two parse-clean imports of the same dependency package and module under
different explicit aliases remain valid schema routes. Either alias and the
full module path resolve the same schema identity. Repeating the same package,
module, and alias is a duplicate and resolves no dependency schema. A
syntax-recovered dependency import also resolves no dependency schema.
Consumer imports do not participate in package-alias target resolution.
Invalid-cased, unresolved, wrong-kind, transitive, non-exported, and
ambiguous aliases return successful empty reference results. These rules also
exclude module qualifiers, alias-target expressions, package implementation
sources, comments, strings, fields, and unrelated declarations.
An ineligible standard-library alias blocks fallback to a same-spelled
standard-library schema. It remains a distinct declaration rather than
becoming or merging with the schema identity, so selecting it returns the
existing successful empty reference result.

When `include_declaration` is true, an eligible workspace declaration is
added as a `file:` location. In project scope, an eligible direct-dependency
or standard-library declaration is added as a `veln-pkg:` location; single-file
scope never adds a package declaration. The declaration is inserted before
sorting and paging. Package implementation locations remain excluded.

The cursor authenticates the process, generation, project, source selection,
scope, declaration policy, and page size. It is single-use. The server retains
at most 64 unfinished results in FIFO admission order. Refresh invalidates live
cursors as `stale_snapshot`; eviction does the same. Malformed, tampered,
foreign, post-restart, or consumed cursors return `invalid_cursor`, with
`details: {}`. Invalid request shapes and failed initial captures do not
consume a cursor. Continuation consumes its cursor before issuing a later one;
the final page releases its retained result. There is no time-based expiry.
A later reuse of an admission slot can classify an old authenticated cursor as
`invalid_cursor`; it never revives.

A successful refresh replaces roots, increments generation, and invalidates
cursors. A failed refresh preserves roots, generation, diagnostics, and
navigation. Stable capture retries are bounded; exhaustion returns
`snapshot_changed` without success-only fields. A failed initial references
capture preserves published resources, the prior navigation selection, and
all existing cursors; it neither creates nor consumes a cursor. If dependency
admission would exceed the retained source-snapshot or documentation-revision
capacity, definition and references return `resource_capacity` without partial
locations, scope, or new resources.

## References

Closed input and result schemas are in `crates/veln-mcp/schemas/mcp/v1/`.
Navigation serialization is implemented by `crates/veln-mcp/src/definition.rs`
and `crates/veln-mcp/src/references.rs`; source presentation is implemented by
[`presentation.rs`](../../crates/veln-mcp/src/presentation.rs); rename
conversion is implemented by
`crates/veln-mcp/src/rename.rs`; cursor retention is implemented by
`crates/veln-mcp/src/reference_pagination.rs`. Protocol regression tests are in
`crates/veln-mcp/src/server/tests/`. Dependency-resource tests use deterministic
work counters to check one snapshot capture and one documentation generation
per admitted dependency. Their capacity cases check that either overflow
performs no documentation generation and preserves prior lists, search
candidates, and exact reads. Elapsed time is reported only as supporting
evidence, not as a threshold. The checked embedded standard-library
package-documentation bundle and generator contract are maintained by
`tools/veln-repo-mcp-standard-library-docs/`; bundle validation and MCP resource
transcripts check that generator-contract changes rotate exact documentation
URIs without rotating the package snapshot. Checked rename transcripts cover
saved workspace results, supported symbol classes, recovery identities,
unsupported boundaries, and anonymous boundaries under
`examples/specification/mcp/rename-*`.
The checked
[`language-reference-resources`](../../examples/specification/mcp/language-reference-resources/)
transcript covers language index and topic discovery, exact reads, documentation
tool projections, search, and rejection of unknown snapshot URIs. The
transcript reads the index URI from the resource list and follows a topic link
in that index for `resources/read`. Its `read_doc` call uses the topic URI from
the resource list. Successful reads do not pin a snapshot digest. A catalog
content change rotates those URIs without changing the MCP list, read, or
documentation-tool contracts described above. The server tests in
`crates/veln-mcp/src/server/tests/language_tools.rs` also check that `read_doc`
rejects a well-formed but noncurrent snapshot digest.
The interactive CLI test in
[`package_documentation_resources.rs`](../../crates/veln-cli/tests/toolchain_harness/package_documentation_resources.rs)
follows the listed index and exact module/declaration links without pinning
snapshot digests or resource-list positions. Together with the
`tools/veln-repo-mcp-standard-library-docs/src/tests/publication_content.rs`
bundle publication-content tests,
it covers discovery and exact reads for the embedded package catalog,
including the public `net::WriteAllOutcome` declaration, the
progress-preserving `net::write_all` resource, the public `net::system()`
handler declaration resource, the public `observe::noop()` and
`observe::recording(Recording)` handler declaration resources, the production
policy and health types, the production constructor and health snapshot
functions, the `observe::production(Production)` handler declaration resource,
the buffered handler, buffered span admission, and buffered shutdown
declarations in the public `observe` module index, the public `trace` module
and `trace::in_span` function resource, the public `num::int` and `num::float`
module-value signatures and documentation, and the exclusion of private host
adapters, private numeric scalar bridges, and private `Span` constructors.
The checked
[`callsite-presentation`](../../examples/specification/mcp/callsite-presentation/)
transcript covers modifier and empty-body built-in completion, an ordinary-body
boundary, call-site-aware signature help without hidden-parameter arity,
`invalid_path` and `invalid_position` completion failures, and successful
completion from the same saved source after those failures. It also covers the
eligible position before a trailing header comment and the in-comment and
end-of-line boundaries. Its signature-help checks cover the declaration-header
boundary, bare ordinary and qualified `handle` function calls, the bare
`handle` operator boundary, and an enclosing call whose argument uses grouping
parentheses. A signature-help failure between references pages demonstrates
that presentation failure preserves a live references cursor. The same
transcript uses a source over the implementation's structural-work budget to
check empty completion, `null` saved-navigation signature help, unchanged
workspace selection, and a subsequent successful completion from another
saved source.
The checked
[`variance-presentation`](../../examples/specification/mcp/variance-presentation/)
transcript pins the structured signature label and parameter array for
covariant, contravariant, invariant, and irrelevant source ADTs plus function
input and result types. The
`examples/specification/mcp/numeric-conversion-signatures/case.toml` transcript
checks that signature help shows the declared monomorphic types for both
[imported standard numeric conversions](standard-library-numeric-constants.md#usage),
including the `Option<Int>` result of `int::from_float`. The checked
[`variance-failure-workspace-nonpublication`](../../examples/specification/mcp/variance-failure-workspace-nonpublication/)
transcript checks that a first rejected workspace analysis returns its variance
diagnostic without publishing the rejected definition, completion item, or
signature. Stateful MCP server regressions check that a prior successful whole
workspace state is retained and that scope eviction remains non-publishing.
The checked
[`explicit-import-alias-navigation`](../../examples/specification/mcp/explicit-import-alias-navigation/)
transcript covers workspace and direct-dependency qualified completion
provenance and empty results for colliding, invalid-cased, and recovered
aliases. Shared language-service tests keep same-spelled aliases in different
importing modules distinct and check alias and member presentation together.
The checked
`examples/specification/mcp/references-recovery-navigation/` transcript covers
recovery selection from a declaration and reference, declaration exclusion and
inclusion, an empty linked-reference set, saved coordinates, sorting, and
pagination.
The checked `examples/specification/mcp/cleanup-region-navigation/` transcript
covers definition, references, rename, an edit-free rename-conflict response,
an allowed equal-name rename across disjoint `begin` scopes, and nested cleanup
scopes in call arguments, list elements, and record field values.
The checked `examples/specification/mcp/references-workspace-effect/` transcript
demonstrates Unicode-scalar locations, declaration inclusion, sorting, and
pagination for workspace effect and effect-operation references.
The checked
`examples/specification/mcp/references-workspace-imported-effect-operation/`
transcript demonstrates the same contract across a public owning effect and
its explicitly imported operation leaves.
The checked
`examples/specification/mcp/references-workspace-handler-operation-clause/`
transcript demonstrates heading selection and declaration, perform, and clause
pagination boundaries for the shared operation identity.
The checked `examples/specification/mcp/references-workspace-handler/`
transcript demonstrates the same location, declaration, ordering, and
pagination contract for workspace handler references.
The checked
`examples/specification/mcp/references-workspace-imported-handler/` transcript
demonstrates imported handler definition, full-path and implicit-alias
handler-name ranges, declaration policy, deterministic ordering, and
pagination.
The checked
`examples/specification/mcp/references-direct-dependency-handler/` transcript
demonstrates a canonical retained dependency definition, workspace-only
references, declaration exclusion, and declaration-inclusive sorted
pagination.
The checked
`examples/specification/mcp/references-standard-library-handler/` transcript
demonstrates standard-library-relative, canonical `std::`-qualified, and
unique-alias selection of one canonical retained standard-library definition,
workspace-only references, declaration-inclusive project pagination, and
package-declaration exclusion for single-file scope. It also checks empty
definition and reference results when the standard-library alias collides with
a workspace import's implicit leaf alias and when a duplicate exact
standard-library route blocks fallback to an unrelated standard-library
alias.
MCP unit regressions exercise every imported workspace-handler exclusion
specified above. They verify that each empty definition and reference result
preserves an unrelated valid handler result. Capture-failure coverage also
creates a cursor from an imported-handler reference result before the failure,
continues that cursor afterward, and checks that its next page still contains
the locations from the original captured handler result.
The paired harness in
[`saved_navigation_conformance.rs`](../../crates/veln-cli/tests/toolchain_harness/saved_navigation_conformance.rs)
drives MCP and LSP from one unchanged saved workspace. It collects MCP
continuation pages, normalizes both protocol results to retained source
identities and one-based Unicode-scalar half-open ranges, and compares the
complete definition and reference outcomes. Its matrix covers LF and CRLF
sources, UTF-16 conversion around non-BMP scalars, token ends, empty and
invalid selections, package identities, declaration policy, module
immutable-value references, and state after a failed request. It also compares
the recovery definition and complete recovery reference set with declaration
exclusion and inclusion. The matrix also compares an imported public handler
definition and its complete declaration-inclusive and declaration-excluding
reference sets. For a retained direct-dependency handler, it compares the
canonical package definition and workspace-only references, verifies LSP
package-declaration exclusion, and collects the one MCP package declaration
across declaration-inclusive continuation pages.
It repeats that comparison for a retained standard-library handler selected
through standard-library-relative, canonical `std::`-qualified, and
unique-alias applications.
Focused regressions in
[`navigation_handler_references.rs`](../../crates/veln-language-service/src/tests/navigation_handler_references.rs)
and
[`workspace_handlers.rs`](../../crates/veln-mcp/src/server/tests/references/workspace_handlers.rs)
verify equal-name owner separation, exact retained `std` revision identity,
revision-scoped source-resource reads, selected-project isolation, the complete
standard-library rejection matrix, and empty MCP wrong-kind projection without
changing an unrelated valid identity. The
project-isolation regression selects checked embedded `net::system`
applications through schema-valid public `tools/call` requests and compares
the complete canonical `resources/read` result. It also verifies that
navigation and resource responses expose no standard-library source or build
path.
