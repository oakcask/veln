---
role: reference
authority: normative
update-when: The standard-library test placement or helper naming policy, CLI integration harness discovery inventory, manifest grammar, common JSON assertion operations, file assertion operations, binary-fixture schema-reference resolution, structured JSON-RPC input directives, interactive protocol response references, identity selectors, source-derived ranges, interactive MCP cursor directive, decoded LSP or MCP JSON Pointer token model, decoded MCP JSONL output assertion model, scoped Veln effect fixture support, fixture command timeout or process-tree termination behavior, fixture diagnostics, semantic case baseline, saved-navigation cross-adapter conformance contract or executable evidence, manifest authoring policy, case-text fixture sidecar or fixed-offset source fixture checkout convention, workspace-file URI directive convention, source-error guard evidence, or debugger evidence for JVM HTTP/2 join cancellation and observer failure changes.
---

# Toolchain Test Harness

This page specifies the implemented CLI integration test harness. It is a
reference for test organization, not a source for command behavior.

## Read First

- Command behavior belongs in
  [../specification/commands.md](../specification/commands.md).
- JSON output behavior belongs in
  [../specification/json-output.md](../specification/json-output.md).

## Read When

- Add a case under `toolchain_cases/` when behavior must be checked through the
  public CLI.
- Change this harness when a manifest needs a reusable assertion shape, command
  environment, repeated invocation, or fixture setup rule.
- JVM backend fixtures exercise the implemented bytecode path by default.

## Test Placement Policy

After choosing the test location, use [Unit Test Design](unit-test-design.md)
for Rust tests of the harness itself, other Rust tests, and standard-library
companions. The harness case rules below govern integration cases.

Standard-library API behavior belongs in companion `.test.veln` files under
`crates/veln-stdlib/veln/`. Assert returned values, error variants or messages,
boundary conditions, ordering, and preserved input state directly there.
Using an API as fixture setup does not establish coverage of its contract.
Run the standard-library behavior suite with `bash scripts/agent-stdlib-test`.

### Standard-library test helper modules

Use the following names under `crates/veln-stdlib/veln/`. Keep helpers local to
their companion unless another test module needs to share them.

| Role | Filename | Distribution |
| --- | --- | --- |
| API tests and their local helpers | `foo.test.veln` | Excluded |
| Internal helpers shared by test modules | `foo_test.veln` | Excluded |
| Library-provided test support for consumers | `foo_testing.veln` | Included |

Name a shared helper after the module or capability it supports; add a purpose
when needed, such as `io_copy_test.veln`. Place it beside the supported module.
A cross-module capability helper such as `clock_test.veln` may live at the
standard-library source root.

An internal shared helper is an ordinary module and may declare `pub` items
for other tests to import. It has no companion privilege to access private
items of the supported module. A companion may contain private helper
functions, types, and handlers, but cannot publish declarations for sharing.
Keep scoped fake handlers in the separate support required by the effect-test
policy in the root `AGENTS.md`.

Production modules must not import internal test helpers. The bundle tests
check this import boundary and the exclusion of `_test.veln` and `.test.veln`
sources. `_testing.veln` is a regular distribution source; expose its public
API to consumers through `[lib].exports` when intended. Reviewers verify the
helper's intended audience and naming because filenames alone cannot establish
whether code is test-only. Run `bash scripts/agent-test -p veln-stdlib` for the
bundle checks.

### Toolchain integration boundary

The toolchain harness owns integration contracts. This placement rule applies
to both `crates/veln-cli/tests/toolchain_cases/` and `examples/specification/`.
Wrapping an API result in stdout or run JSON does not make its value a CLI
contract. Running a program on the JVM does not by itself justify a backend
case.

| Assertion under review | Placement |
| --- | --- |
| String splitting, container transformations, fallible traversal, byte bounds, hex input rejection, or bounded chunk production | Standard-library companion test |
| CLI exit status, JSON envelope or diagnostic rendering, test discovery, or command-selected inputs | Toolchain case |
| A specific compiler or backend regression, or integration with a real host resource | Test at that integration boundary; retain stdlib tests for the API contract |

For every added or expanded toolchain case that exercises a standard-library
API, authors and reviewers must identify the integration contract and the
assertion that would detect its failure. State that rationale in the case's
source or manifest comment. Keep only the inputs and permutations needed for
that contract. Put API behavior permutations in companion tests, even when a
toolchain smoke case uses the same API.

Reject a new or expanded case when its only failure condition is an incorrect
API result and no independently identified integration contract requires the
case. Check the corresponding stdlib assertions rather than accepting an API
call, fixture helper, or passing toolchain case as evidence of behavior
coverage. A CLI diagnostic case can check rendering while a companion test
checks the underlying API rejection.

When relocating existing API behavior checks, establish equivalent direct
stdlib assertions before removing the toolchain assertions. Preserve any
independent integration coverage. Existing cases are not precedents for new
API-only toolchain coverage.

This semantic placement rule is enforced by author and reviewer inspection.
Harness manifest validation does not establish compliance. Reassess the rule
if the stdlib test runner cannot express a required API observation; document
the missing capability and the boundary covered by any necessary integration
case instead of using an API-name blacklist.

## Case Layout

The CLI harness discovers case directories from one authoritative inventory.
The configured roots are `tests/toolchain_cases/` and
`examples/specification/`. Each descriptor records its root identity and
slash-separated case directory. Descriptor order is deterministic by the
root-qualified UTF-8 spelling, so cases with the same suffix under different
roots remain distinct.

A configured discovery root is a regular container. It must not be a symbolic
link, Windows reparse point, or other link-like entry, and it must not contain
a root-level `case.toml`. A directory with `case.toml` is a case root, but
discovery still walks below it to reject a nested `case.toml`. A nested
manifest is invalid because it would create a hidden case boundary. Discovery
also rejects symbolic links, Windows reparse points, and other link-like
entries below either root. The failure identifies the offending entry and
directs the author to use one visible, portable case boundary made of regular
fixture entries.
The preflight keeps descriptors discovered before an independent structural
error, and it still scans their manifests for policy findings. Missing roots,
links, or nested manifests do not suppress encoded line-break findings from
other reliably discovered cases. A malformed manifest also reports policy
findings collected before the syntax failure when the lexer can identify the
earlier string tokens.

The build preflight creates the generated test list from the shared inventory.
Generated cases pass a process-wide runtime barrier before manifest loading,
skip evaluation, fixture setup, or command execution. The barrier rediscovers
the current inventory and compares it with the generated list. A mismatch
fails every generated case with added or removed descriptors and directs the
maintainer to rebuild the harness.

The `runtime_inventory_barrier_*`, `toolchain_policy_preflight_*`, and
`synthetic_policy_guard_*` tests in `toolchain_harness.rs` are the executable
evidence for stale generated inventory, shared policy preflight, and
before-lifecycle ordering. The stale generated inventory test exercises the
generated-case entry path, so the production guard reaches the runtime
inventory comparison before skip evaluation, fixture copying, resource loading,
or command execution.

Cases are grouped by command or behavior area. The harness owns command
execution, fixture copying, exit-status checks, stream checks, JSON
assertions, diagnostic selectors, file content assertions, and file absence
assertions.

Non-interactive `veln` fixture commands have a 30-second execution limit. On
Unix, the harness starts each command in a separate process group and
terminates that group on timeout so descendant processes cannot retain output
pipes. On other platforms, it terminates the direct child. The harness reaps
the child before reporting a timeout and includes the fixture label plus the
captured standard output and standard error in the failure.

## Manifest Fields

- Invocation and fixture setup: `command`, `stdin`, `stdin_file`,
  `stdin_jsonrpc_file`, `repeat`, `[env]`, `[tools]`, `[requires]`, and
  `[skip]`.
- Observable command results: `exit`, `[stdout]`, `[stderr]`,
  `[help]`, `[[json_assert]]`, `[[result_value_assert]]`,
  `[[lsp_assert]]`, `[[mcp_assert]]`, `[[diagnostics]]`, `[[file_assert]]`,
  `[[binary_fixture]]`, and `[[output_chunk_list]]`.
- Manifest-failure checks: `[manifest_error]`.
- External tool setup: `[tools] java = "missing"`, `"fake-success"`,
  `"fake-java-modern-underscore"`, or `"real"` and `[tools] git = "missing"`
  or `"real"`. The modern-underscore Java fixture reports `25_0` for the
  version probe and records any entry-launch attempt through `JAVA_MARKER`.

## Manifest Value Syntax

Every scalar string field and string-array element accepts the four TOML 1.0.0
string forms: basic, literal, multiline basic, and multiline literal. Basic
strings decode the TOML escapes for backspace, tab, line feed, form feed,
carriage return, quote, backslash, and four- or eight-digit Unicode scalars.
Literal strings do not decode escapes. String tokens reject invalid Unicode
scalars and the unescaped control characters excluded by TOML 1.0.0.

The first physical newline after a multiline opener is omitted. Later physical
newlines decode to LF. A multiline basic line-ending backslash folds the next
physical lines and their surrounding whitespace. Multiline strings preserve
all other spaces and tabs. Runs of one or two delimiter quotes are content. A
closing run of three, four, or five quotes contributes zero, one, or two final
quotes. A longer run is invalid.

String-array fields accept physical newlines, comments between tokens, empty
arrays, and a trailing comma. They reject non-string elements and nested
containers. A JSON-valued `equals` field accepts physical multiline JSON arrays
and objects with nested JSON containers for `[[json_assert]]`,
`[[result_value_assert]]`, and `[[binary_fixture]]` fields that compare
structured values. JSON containers retain JSON grammar: manifest comments,
trailing commas, literal strings, and multiline TOML strings are invalid. A
complete manifest string token used as `equals` becomes a JSON string value.
JSON string escapes decode UTF-16 surrogate pairs to one scalar value and
reject unpaired high or low surrogates.

LF and CRLF each count as one physical newline. Physical newlines inside
multiline strings normalize to LF, including mixed-line-ending manifests. A
lone CR is invalid. Manifest failures report a one-based physical line. Local
token and JSON grammar failures take precedence over missing outer manifest
delimiters, including incomplete JSON object members, array elements, escapes,
and strings. If clean end of input leaves only delimiters missing, the failure
points to the innermost unmatched opener. A fixed-width Unicode escape that is
cut short by end of input, LF, or CRLF fails on the line where that escape
begins.

The table-driven `manifest_*` tests in `toolchain_harness.rs` are the
executable evidence for string forms, escapes, folding, quote runs,
indentation and closing delimiters, physical-newline equivalence, schema
selected string arrays, field-directed containers, trailing tokens, and exact
error lines. The complete harness target checks existing cases against their
manifest expectations.

The manifest policy scanner uses the same lexer provenance. It examines every
TOML string token and every string token inside JSON-valued manifest fields,
including nested JSON object keys, object values, and array values. JSON string
tokens use JSON escape semantics, so valid JSON escapes such as `\/` do not
fail the policy scan, while invalid JSON string escapes are retained as
manifest policy scan failures. The predicate rejects a decoded LF or CR that
comes from an escape, and it rejects decoded text that spells a line-break
escape such as `\n`, `\r`, `\u000A`, `\u000D`, `\U0000000A`, or
`\U0000000D`. Physical newlines inside multiline strings are valid. Comments,
separate string tokens, non-string values, and sidecar files are outside this
predicate.

Policy findings are sorted by root-qualified path, source line, token span,
and category. A finding identifies the manifest field, location, offending
spelling, the replacement action, and the reviewability reason: line structure
belongs in physical multiline text or a sidecar so fixture changes remain
visible. If manifest lexing stops at a boundary error such as an unterminated
string or lone carriage return, the policy scan still reports findings from
completed earlier statements before it reports the manifest syntax failure.
The preflight aggregates those retained findings with skipped-case,
unavailable-tool, and malformed-manifest failures in deterministic
root-qualified order. The summary reports both the total number of problems
and the number of distinct affected manifest descriptors.

## Output Cases

Use `exit`, `[stdout]`, and `[stderr]` for command-visible output. Stream
sections accept `format = "empty"`, `"text"`, or `"json"` where JSON is valid
for stdout, plus `contains`, `contains_file`, `contains_files`,
`not_contains`, `not_contains_file`, and `not_contains_files` fragments for
stable text checks. Fragment fields append in manifest order and may repeat
when a file-backed fragment belongs between inline fragments. Stream exact
equality uses `equals_file`; the harness reads the expected text from the
discovered case before the command runs.

Use `stdin_file` when command input is easier to review as a case text file.
Use a `.raw` sidecar for `stdin_file` when the input protocol includes bytes
whose framing must survive repository checkout exactly, such as LSP JSON-RPC
headers and their CRLF separators.
MCP cases use `stdin_file` with stream fragments or `equals_file` sidecars when
the behavior under test is the newline-delimited stdio protocol itself. Keep
those fixtures as ordinary `case-text/` files when LF-normalized JSON lines are
the intended observable bytes.

An MCP `stdin_file` can use `$mcp_cursor:<response-id>` as a JSON string value
when a later request must use `next_cursor` from an earlier response. The
harness writes one input line and reads one response before processing the next
line. It replaces the first cursor directive on the current line with
`result.structuredContent.next_cursor` from the already received response whose
integer `id` is `<response-id>`. The fixture fails if that response is absent or
does not contain a string cursor. Use this directive only in MCP streams where
every input line produces one response.

The interactive CLI test in
[`package_documentation_resources.rs`](../../crates/veln-cli/tests/toolchain_harness/package_documentation_resources.rs)
checks embedded standard-library documentation discovery and exact reads through
the running CLI. It selects the index by name and module/declaration links by
label, checks link revision identity and the unlisted-resource boundary, and
rejects a changed documentation digest. Responses and EOF shutdown have bounded
waits; assertion failures kill and reap the child. Detailed public signatures
and documentation content are checked in the generated-bundle package tests.

Use repeatable `[[mcp_assert]]` sections to check decoded newline-delimited
JSON-RPC responses from `veln mcp` stdout. Each nonempty stdout line must
decode as one JSON object. Malformed JSON and non-object lines fail decoded MCP
assertions before any response-local assertion runs. Each assertion selects
exactly one response by `id`, where the manifest value must be a JSON string or
syntactically integer JSON number. Integer selector IDs are accepted even when
their token is outside the harness `i64` storage range. Non-integer decimal and
exponent number tokens are not selector IDs. A missing selected ID fails. More
than one response with the selected ID fails. Other response IDs can be present
in the same stream.

Each MCP assertion declares `path` as an RFC 6901 JSON Pointer. The empty
pointer selects the complete response. A nonempty pointer must start with `/`.
The pointer escape sequences `~0` and `~1` decode to `~` and `/`. A missing
path can satisfy only `missing = true`; invalid traversal through a scalar or
noncanonical array index fails. A pointer token that starts with
`$workspace_file_uri:` is replaced with the canonical `file:` URI for the
workspace-relative file named after the prefix before selection. This lets a
decoded assertion select object members keyed by workspace file URI without
storing the copied workspace path.

Each MCP assertion declares exactly one of `equals`, `equals_file`,
`equals_json_file`, `equals_response`, `source_range`, `contains`, `length`,
`workspace_file_uri`, or `missing = true`. `equals` and `equals_json_file` use
the common JSON equality rules below. `equals_file` requires the selected value
to be a JSON string and compares it with the exact sidecar contents.
`equals_json_file` parses the sidecar while the manifest loads. Invalid JSON
reports the manifest line plus the `mcp_assert` index, response selector, JSON
Pointer path, and operation. `equals_response = {"id": <id>, "path":
"<pointer>"}` compares the selected subtree with the subtree selected by that
response identifier and JSON Pointer in the same decoded stream. Both response
identifiers follow the MCP selector rules, and both pointers expand workspace
file URI tokens before exact JSON comparison.
`contains` uses the common string-containment contract below. `length`
requires a JSON array at the selected path and checks its exact element count.
`workspace_file_uri` requires a JSON string at the selected path and compares
it with the canonical `file:` URI for one existing regular
workspace-relative file in the copied case project. The URI spelling matches
the `definition` MCP producer, including percent-encoding native non-Unix path
separators instead of normalizing them to `/`. The operand rejects absolute
paths, empty paths, `.`, `..`, empty segments, backslashes, symbolic links,
Windows reparse points and other link-like path components, non-file entries,
and canonical paths that leave the workspace root.

Use `stdin_jsonrpc_file` for an ordered UTF-8 JSON array of JSON-RPC requests
and notifications. It is mutually exclusive with `stdin` and `stdin_file`.
An object containing only `$case_text` replaces that object with the exact text
of a case-relative sidecar. An object containing only `$workspace_file_uri`
replaces that object with the canonical `file:` URI for one safe
workspace-relative regular file after the case is copied. The URI directive
uses the same path-safety contract as the common `workspace_file_uri`
assertion operation.
Each array element must be an object. Its `jsonrpc` member must be `"2.0"`.
Its `method` member must be a string. An `id` may be absent, a string, a
number, or null. A `params` member may be absent, an object, an array, or null.
The harness rejects response-shaped input containing `result` or `error`. It
does not reject unknown methods, extension members, duplicate identifiers, or
method-specific parameter values. The standard envelope members `jsonrpc`,
`method`, `id`, and `params` must not appear more than once in the same
message object, including when one duplicate spelling has an otherwise valid
value and another duplicate spelling has an invalid value. JSON string escapes
in the request file decode paired UTF-16 surrogates before framing and reject
unpaired surrogate units before command startup.
Duplicate extension members are retained. If a `$workspace_file_uri` directive
appears below a later duplicate extension member, the harness materializes that
same member and does not rewrite an earlier member with the same name.

Any complete object value or array element in a structured request may use a
`{"$case_text":"relative/path"}` directive. The object must contain only that
member, and its value must be a string. The harness recursively replaces the
directive with the exact UTF-8 snapshot supplied by the case-relative file
rules below. Object member order, array element order, a byte-order mark,
CRLF, non-ASCII text, and a final line break remain observable through the
serialized string value.

The harness serializes each expanded message as compact deterministic JSON. It
prefixes the body with `Content-Length: <UTF-8 byte length>\r\n\r\n` and
concatenates frames in array order. Malformed JSON, root and element kind
failures, envelope failures, malformed directives, and case-file failures stop
manifest loading before skip evaluation, fixture copying, or command startup.
Failures identify the indexed message when the malformed input follows a
complete preceding array element. Failures identify the JSON value position
when a parsed value supplies that context. The `manifest_jsonrpc_*` tests in
`toolchain_harness.rs` are the executable evidence for the accepted envelope
matrix, exact framing, recursive expansion, resource boundaries, and lifecycle
ordering. Existing `stdin`, `stdin_file`, and raw `.raw` framing cases keep
their prior behavior.

Use repeatable `[[lsp_assert]]` sections to check decoded JSON-RPC messages
from `veln lsp` stdout. Each section selects exactly one response with `id`, or
one notification with `method` and an optional zero-based `occurrence` that
defaults to zero. It then selects a value with an RFC 6901 JSON Pointer in
`path`, including the empty pointer for the complete message. Pointer syntax is
validated while the manifest loads. A pointer token that starts with
`$workspace_file_uri:` is replaced with the canonical `file:` URI for the
workspace-relative file named after the prefix before selection. This lets a
decoded assertion select workspace-edit arrays keyed by URI while keeping the
manifest independent of the copied workspace path.

On protocol arrays, a pointer token `$field=value` selects the unique object
whose named string field equals `value`. `$value=text` selects a unique string
array element. Standard pointer escaping applies inside each token, including
`~1` for slashes in package names. No match is a missing path; multiple matches
are an invalid traversal even for `missing = true`. Object-member traversal
and ordinary JSON assertions retain their existing pointer semantics. Use
identity selectors for tool and resource metadata. Assert ordering separately
when ordering is the contract, rather than fixing an unrelated entry's index.

Each LSP assertion declares exactly one of `equals`, `equals_file`,
`equals_json_file`, `equals_response`, `source_range`, `contains`, `length`,
`workspace_file_uri`, or `missing = true`. `equals` and
`equals_json_file` use the common JSON equality rules below. `equals_file`
requires the selected value to be a JSON string. `equals_json_file` parses the
sidecar while the manifest loads. Invalid JSON reports the manifest line plus
the `lsp_assert` index, response or notification selector, JSON Pointer path,
and operation. The remaining operations use the common contracts below. A
missing path can satisfy `missing = true` only after its response or
notification exists.

Both protocol assertion kinds support `equals_response = {"id":1,"path":"/result"}`.
It compares the selected value with the selected subtree of exactly one response
in the same invocation. Missing or duplicate reference responses fail.
`source_range = {"id":3,"path":"/result","declaration":"pub fn byte(","symbol":"byte"}`
compares a range with the symbol's position in returned source text. The
referenced text must contain exactly one declaration fragment. The fragment
must contain the nonempty symbol exactly once. LSP ranges use zero-based lines
and UTF-16 columns; MCP ranges use one-based lines and Unicode-scalar columns.
Both ranges are half-open. Added preceding source lines change the expected
range without changing the fixture. Wrong symbol locations still fail.

An object containing only `$response` in a protocol request resolves a prior
response at execution time. Its operand requires `id` and `path`, for example
`{"$response":{"id":2,"path":"/result/uri"}}`. The selected JSON value replaces
the entire directive, preserving its type and JSON escaping. An optional
`link` string selects the unique Markdown link with that exact label from
selected text. An optional `replace` pair `["from","to"]` replaces exactly one
occurrence in the selected string, after link selection. This supports rejected
URI variants while preserving the discovered snapshot identity. Missing or
duplicate responses, ambiguous links, missing replacement text, and invalid
traversals fail the fixture instead of sending an unresolved directive.
Unknown or duplicate fields and malformed operands fail before skip evaluation
or process startup. References can only consume responses already received.

Conversations containing response directives exchange requests interactively.
The harness preserves notifications while waiting for the matching response,
and sends request notifications without waiting for a reply. Each complete
conversation, including writes and EOF shutdown, has a 30-second deadline.
Both output pipes are drained during the conversation. Failure kills and reaps
the fixture process tree on Unix, or the direct child on other platforms.
Use structured LSP input so transport lengths are computed after substitutions.
The `protocol_contracts::tests::*`, `protocol_exchange::tests::*`, and
`lsp_response_equality_checks_the_selected_response` tests cover these contracts.
The resource and navigation specification cases exercise them through the CLI.

The harness requires stdout to be a complete ordered sequence of
`Content-Length` frames before it evaluates LSP assertions. Malformed or
partial framing, trailing bytes, invalid JSON message bodies, and duplicate
response identifiers fail decoded assertions for that invocation. Exit status,
raw stdout, raw stderr, decoded LSP assertions, and decoded MCP assertions run
as independent checks within one invocation, so one failed command result does
not hide later command-result failures for the same run. Repeated invocations
decode and assert their own streams; failures are reported by run and manifest
assertion order. The
`decoded_lsp_*`, `raw_stdout_and_decoded_lsp_*`, and
`repeated_run_failures_*` tests in `toolchain_harness.rs` cover the transport,
selector, pointer, operation, independence, and aggregation boundaries.

The `publish-diagnostics`, `semantic-tokens`,
`semantic-tokens-unsaved-change`,
`adt-variant-refinement-diagnostics`,
`adt-variant-refinement-semantic-tokens`,
`adt-variant-refinement-semantic-token-boundary`,
`adt-variant-refinement-navigation`,
`adt-variant-refinement-alias-navigation`,
`explicit-import-alias-navigation`,
`module-value-navigation`,
`module-value-navigation-boundaries`,
`module-value-package-occurrence-provenance`,
`saved-navigation-cross-adapter`,
`identifier-casing-snapshot-boundary`,
`identifier-casing-overlay-boundary`, and
`identifier-casing-recovery-navigation`,
`identifier-casing-handler-binding-navigation`, and
`identifier-casing-rename-boundary`, and
`references-workspace-effect`,
`references-workspace-imported-effect-operation`,
`references-workspace-handler`,
`references-workspace-schema-composition` and
`references-workspace-schema-alias`, and
`references-dependency-schema-composition` and
`references-dependency-schema-operation` and
`references-dependency-schema-alias` LSP cases use structured request fixtures
with decoded LSP assertions. Those cases use
`$workspace_file_uri` directives for document URIs and, when open-document
content must replace saved source text, `$case_text` sidecars for exact UTF-8
document text. Their decoded assertions cover initialization capability
values, non-empty and cleared diagnostic notifications, complete semantic
token data, selected workspace diagnostics, recovery definition, references,
and prepare-rename results for unique compatible invalid declarations,
lexical bindings, and handler bindings, empty navigation results for
ambiguous, incompatible-role, shadowed, qualified, and out-of-scope recovery
rejection rows, valid bare
nullary constructor precedence over recovery navigation, workspace schema-alias
declaration inclusion, rename invalid-case
and conflict errors, edit-free rename failures, and shutdown responses. The remaining legacy LSP request streams have also
migrated to structured JSON arrays. Dedicated transport tests retain raw
framing checks, including malformed and truncated frames.

The `references-workspace-effect` LSP specification case uses decoded
assertions for exact effect and effect-operation reference locations,
declaration inclusion, and UTF-16 coordinates.
The `references-workspace-imported-effect-operation` LSP specification case
uses decoded assertions for an imported operation definition, exact local and
imported operation-leaf references, declaration inclusion, deterministic
ordering, and UTF-16 coordinates.
The `saved-navigation-cross-adapter` LSP specification case uses decoded
assertions for direct `params.position` validation, invalid-coordinate errors,
empty rename edits for invalid names, and successful navigation repeated after
failed requests. Its paired LSP/MCP conformance harness also normalizes a
retained direct-dependency handler definition and reference set, then repeats
that comparison for a retained standard-library handler selected through its
standard-library-relative path, canonical `std::`-qualified path, and a unique
import alias. It checks LSP package-declaration exclusion and collects one
declaration from paginated MCP references when inclusion is requested.
The `module-value-navigation-boundaries` LSP specification case uses decoded
assertions for qualified lexical-shadowing selection, retained-dependency
bare-export conflicts, and declaring-module import precedence.
The `cleanup-region-navigation` LSP specification case uses decoded assertions
for definition, reference, and rename locations across `begin` and `defer`
scopes, including the boundary before a multiline `let` initializer completes,
an edit-free rename conflict with an enclosing parameter, an allowed
equal-name rename across disjoint sibling `begin` scopes, and prepare-rename
selection from an outer tail use and a deferred use.
The `callsite-presentation` LSP specification case uses decoded assertions for
call-site modifier and built-in-local completion, call-site semantic tokens,
ordinary-binding precedence over same-named functions, bare and qualified
source signature help, the bare `handle` operator boundary, UTF-16 positions,
invalid-position failures, and unchanged retained-source results after those
failures.
The `adt-variant-refinement-diagnostics` LSP specification case uses decoded
assertions for diagnostic codes and messages, exact primary and related UTF-16
ranges from unsaved source text, and cross-source related locations.
The `adt-variant-refinement-semantic-tokens` LSP specification case uses a
decoded complete-token array for refinement classes, modifiers, nested and
qualified forms, and UTF-16 coordinates. Its adjacent `-boundary` case uses
decoded pointer assertions for classifications and exact UTF-16 ranges before
and after an over-limit expression, including an intervening `else if`
structure.
The `adt-variant-refinement-navigation` LSP specification case uses decoded
assertions for direct and alias base definition, shared constructor references,
prepare-rename, constructor and alias rename edits across singleton and union
refinements, and empty results for invalid mixed-base or generic-argument
unions. The adjacent `-alias-navigation` case covers generic,
transitive, and imported workspace aliases while preserving the written alias
rename boundary and UTF-16 ranges.
The `module-value-navigation` LSP specification case uses decoded assertions
for definition, declaration-inclusive references, prepare-rename, and rename
across direct, qualified, and explicit-import-alias references to one module
immutable-value identity. It also checks edit-free rename conflicts when a
consumer module would capture an edited bare reference or an existing bare
reference would become ambiguous.
The adjacent `module-value-package-occurrence-provenance` case checks that an
unresolved workspace occurrence cannot select a package-owned module value at
an equal source path and range, while the valid package reference retains its
package definition and workspace reference result.
The paired `explicit-import-alias-navigation` LSP and MCP specification cases
use decoded assertions for definition, references, and rename on the local
alias qualifier and on a member reached through that qualifier. They check
exact-path precedence, independent mixed alias and exact paths that share a
first segment, contextual identifier spellings, invalid-alias exclusion,
recovered-alias declaration and qualifier exclusion,
recovered-import collision handling, ambiguous exact-path qualifier and member
blocking without alias fallback, navigation beside an unrelated parse error,
invalid-alias exclusion beside an unrelated parse error, and edit-free
reserved-name and namespace-conflict failures, including collision with the
selected alias's own written target. Their exact conflict ranges, edit arrays,
and location arrays also check the LSP UTF-16 and MCP Unicode-scalar
projections of the shared ordered reference sequence. Declaration-inclusive
results retain each adapter's existing placement policy: LSP prepends the
declaration, while MCP includes it in the URI-and-range sort before pagination.

The `decoded_mcp_jsonl_*` and `manifest_mcp_assertions_*` tests in
`toolchain_harness.rs` cover MCP JSONL decoding, ID selection, pointer
escaping, equality, ordered arrays, length, missing paths, dynamic workspace
URIs, and rejection boundaries. The `definition-workspace` MCP specification
case uses decoded MCP assertions for response IDs 3 through 11 and keeps raw
stdout fragments only for incidental initialization and tool discovery text.
The `rename-*` MCP specification cases use decoded assertions for exact edit
locations and ordering, domain failures, empty boundary results, and
state-preservation checks. The saved-workspace case also uses JSON sidecars to
compare the advertised closed input and result schemas.
The `adt-variant-refinement-navigation` MCP specification case uses decoded
assertions for shared constructor and alias definitions, declaration-inclusive
references, constructor and alias-base rename edits, one-based ranges, and
empty results for an invalid mixed-base union.
The `module-value-navigation`, `module-value-rename`,
`module-value-references`, `module-value-workspace-state`,
`module-value-resource-state`, `module-value-dependency-navigation`,
`module-value-dependency-rename`,
`module-value-dependency-reference-state`, and
`module-value-dependency-resource-state` MCP specification cases use decoded
assertions for workspace and direct-dependency definitions, exact workspace
rename edits, an empty package rename, exact workspace and direct-dependency
reference locations, cursor pagination with declaration exclusion and
inclusion, one-based ranges, and unchanged workspace and resource results
after those requests.
The `references-workspace-effect` MCP specification case uses decoded
assertions for exact effect and effect-operation reference locations,
declaration inclusion, Unicode-scalar coordinates, deterministic ordering, and
cursor pagination.
The `references-workspace-imported-effect-operation` MCP specification case
uses decoded assertions for an imported operation definition, exact local and
imported operation-leaf references, declaration inclusion, Unicode-scalar
coordinates, deterministic ordering, and cursor pagination.
The `references-recovery-navigation` MCP specification case uses decoded
assertions for selection from a retained invalid declaration and a linked
reference, declaration exclusion and inclusion, saved Unicode-scalar ranges,
an empty linked-reference set, deterministic ordering, and cursor pagination.
The `cleanup-region-navigation` MCP specification case uses decoded assertions
for definition, reference, and rename locations across the same cleanup-region
scope boundaries, plus an edit-free rename conflict with an enclosing
parameter and an allowed equal-name rename across disjoint sibling `begin`
scopes. The `defer-binding-visibility` check specification case keeps a binding
visible at the `defer` statement visible inside its block and requires a later
binding to remain unresolved there.
The `callsite-presentation` MCP specification case uses decoded assertions for
call-site modifier and built-in-local completion, bare and qualified source
signature help, the bare `handle` operator boundary, invalid path and position
failures, references-cursor preservation, bounded over-budget results, and
unchanged workspace selection and saved-source results after those outcomes.
The `references-workspace-handler` MCP specification case uses the same
decoded assertion model for exact handler reference locations, declaration
inclusion, Unicode-scalar coordinates, deterministic ordering, and cursor
pagination.
The `references-workspace-imported-handler` MCP specification case extends
that model with imported handler definition, full-path and unique implicit
leaf-alias applications, handler-name-only ranges, and continuation
pagination.
The `references-direct-dependency-handler` MCP specification case uses decoded
assertions for the canonical retained package definition, workspace-only
handler references, declaration exclusion, and declaration-inclusive cursor
pagination.
The `references-standard-library-handler` MCP specification case repeats that
model for standard-library-relative, canonical `std::`-qualified, and
unique-alias selection of one retained standard-library handler. It checks
workspace-only project references, declaration-inclusive cursor pagination,
package-declaration exclusion in single-file scope, and empty definition and
reference results when the standard-library alias collides with a workspace
import's implicit leaf alias or with a duplicate exact standard-library route.
The `references-workspace-schema-composition` MCP specification case uses the
same decoded assertion model for canonical reference locations, empty boundary
results, project scope, and isolated single-file scope.
The `references-workspace-schema-alias` MCP specification case uses that model
for exact alias reference locations, alias and target identity separation,
empty unsupported-selection results, project scope, and exact workspace
declaration inclusion. The `references-workspace-schema` case also pins its
exact workspace declaration location. The
`references-standard-library-function-alias` and
`references-standard-library-type-alias` cases pin the canonical package
declaration URI and range when declaration inclusion is enabled.
The `references-dependency-schema-composition` MCP specification case uses that
model for exact workspace-only composition and operation reference locations,
selection parity, and project scope. The
`references-dependency-schema-operation` case preserves operation-only
coverage. Their `references-dependency-schema-operation-boundaries` companion
uses the same model for exact-import precedence, import-order-independent
collisions, cross-module alias targets, and successful empty results at
unsupported, ambiguous, and recovered package-schema boundaries.
The paired `references-dependency-schema-alias` MCP and LSP specification cases
use identical saved sources. Their decoded assertions cover the exact
normalized workspace composition-and-operation union from full and implicit
module paths, direct fields, `Repeat` payloads, and array payloads, alias and
target identity separation, finite same-dependency alias-chain resolution,
qualified cross-module target resolution, separation of top-alias,
intermediate-alias, and terminal-schema selections, and separation of
same-spelled alias identities from different retained dependencies. They also
cover successful empty results for cycles, a chain ending at a private schema,
and a public target in a non-exported source; unsupported target selections;
descendant-project and dependency-package source exclusion; both LSP
declaration-inclusion policies; and null definition and prepare-rename results
plus an empty rename change set when a composition leaf is selected. The MCP
case additionally checks bounded result pagination and cursor continuation.

Use `[[json_assert]]`, `[[result_value_assert]]`, and `[[diagnostics]]` for
semantic checks inside JSON stdout. JSON and result-value assertions accept
`equals`, `equals_file`, `equals_json_file`, `contains`, `length`,
`workspace_file_uri`, or `missing = true`.
`equals_file` compares the selected JSON value as a string and never reparses
the sidecar as JSON. `equals_json_file` parses the sidecar as JSON before the
comparison and uses the common JSON equality rules. `contains` uses the common
string-containment contract below.

Every `equals_file` and `equals_json_file` operand is a case-relative sidecar.
The harness snapshots the sidecar from the discovered case while it loads the
manifest. LSP and MCP file-backed assertion operands are resolved after the
assertion selector and path validate, so sidecar read failures and
`equals_json_file` parse failures can name the assertion section, index,
selector, path, and operation. A command cannot change the expected operand by
modifying its copied workspace.

The `equals` and `equals_json_file` operations in `[[json_assert]]`,
`[[result_value_assert]]`, `[[lsp_assert]]`, and `[[mcp_assert]]` compare JSON
values recursively. Null,
boolean, and string values require the same JSON kind and decoded value. JSON
numbers require the same complete spelling, so `1`, `1.0`, and `1e0` are
distinct. Every affected section accepts those forms as a complete inline
`equals` value. Arrays require the same length and equal values at each index.
Objects require the same member names and recursively equal member values, but
member order does not affect equality.

The `contains` operation in `[[json_assert]]`,
`[[result_value_assert]]`, `[[lsp_assert]]`, and `[[mcp_assert]]` accepts one
inline string operand. The selected value must be a JSON string. The operation
succeeds only when that string contains the operand as one contiguous
substring. An absent selected path, a selected non-string value, and a string
without the operand are distinct assertion failures. Each section retains its
existing selector and path rules: JSON and result-value assertions use their
dot-separated paths, while LSP and MCP assertions use RFC 6901 JSON Pointers.
Result-value assertions still parse the rendered value selected by
`value_path` before applying the operation.

The `length` operation in `[[json_assert]]`, `[[result_value_assert]]`,
`[[lsp_assert]]`, and `[[mcp_assert]]` accepts one non-negative integer that is
representable as a harness collection length. The selected value must be a
JSON array with exactly that element count. A missing path, a selected
non-array value, and a different element count are distinct failures.

The `workspace_file_uri` operation in the same four sections accepts one safe
workspace-relative regular file. The selected value must be a JSON string
equal to the canonical `file:` URI for that file in the copied case workspace.
The operand rejects absolute and empty paths, `.`, `..`, empty segments,
backslashes, links and link-like components, non-file entries, and canonical
paths outside the workspace.

The shared JSON parser stores parsed JSON numbers with their complete source
spelling. Veln-produced integer values remain integer JSON values when command
outputs, diagnostics, repair results, metrics baselines, or parsed
result-value assertions construct them directly. When `[[result_value_assert]]`
parses a rendered result value, integer atoms that fit the harness integer
storage remain integer JSON values, while decimal and exponent JSON number
atoms keep their complete spelling. A parsed JSON integer token compares equal
to a directly constructed integer only when the decimal spelling is identical.
Parsed decimal and exponent tokens remain distinct JSON numbers and do not
become integer-compatible values for non-harness consumers.
`[[result_value_assert]]` reads a rendered result-failure value string from
`value_path`, wraps it as the outer `Err`, and then checks a parsed value path.
Each JSON or result-value assertion must declare exactly one operation.
`missing` is only valid as `missing = true`. The manifest loader rejects an
omitted operation or `missing = false` before it reads later file-backed
operands.

Use `[[file_assert]]` to check command-written files or required absence. For
`equals` and `equals_file`, the command output path is read from the copied
project after execution, while `equals_file` is still read from the immutable
discovered case. For `missing = true`, the copied project path must not exist
after execution. Each file assertion must declare exactly one of `equals`,
`equals_file`, or `missing = true` before later file-backed operands are read.
`missing = false` is rejected while the manifest loads. Diagnostics and help
fragments also accept file-backed text operands where their inline string forms
are accepted. Diagnostic exact messages use `message_file`. Manifest-failure
fragment checks use `[manifest_error]` `contains_file` and `contains_files`.

Use `[help]` for command help output. It checks a help stream, defaulting to
stdout, through stable help fragments instead of full-output equality. Its
fields are `stream`, `summary`, `usage`, `commands`, `arguments`, `options`,
`contains`, `contains_file`, and `contains_files`. `stream` is `"stdout"` or
`"stderr"`. `summary` checks the first help line, `usage` checks the `Usage:`
line, and the list fields check that the matching section heading and listed
entries appear. Help cases should still use `[stdout]` and `[stderr]` for
stream format and emptiness, and should point behavior questions to the
command specification.

File-backed manifest operands use a case-relative portable path. The path
cannot escape the case directory, traverse a link-like entry, or name anything
except a regular UTF-8 file. Link-like operands fail at the offending entry
without following or exposing the target. The harness reads and validates
these files before skip evaluation, fixture setup, or command execution.
Repeated invocations reuse the same discovered text snapshot. Checked-in
files under `case-text/` are checked out as LF-normalized text unless the path
ends in `.raw`, which reserves an exact-byte fixture convention for content
that must not be line-ending normalized.

For a case that asserts fixed byte offsets in a source span, pin each affected
source file's intended checkout line endings in `.gitattributes`. For example,
`examples/specification/check/integer-zero-divisor-control-flow/case.toml`
asserts byte offsets for both the divisor and the related operation. It pins
`main.veln` to LF because a CRLF checkout would shift both offsets. The
`case-text/` rule does not apply to source files outside that directory.

The `manifest_sidecar_*` tests in `toolchain_harness.rs` are the executable
evidence for sidecar path grammar, link rejection, operand cardinality, UTF-8
validation before skip evaluation, exact text comparison, snapshot timing, and
lifecycle ordering.

Use `[[binary_fixture]]` and `[[output_chunk_list]]` only for test-owned binary
fixture evidence. Binary fixture records compare named program-output lines
against complete lowercase hex, decoded counts, optional consumed counts,
stable fixture errors, and byte diagnostic metadata for truncation or invalid
field checks. A binary fixture `schema` may be a same-module schema name or a
qualified schema selected through a valid import in the command's primary
source module. Qualified selection accepts an explicit import alias or the full
written import path, including a dependency import. An exact written path takes
precedence over a qualifier. After that exact module is selected, a missing
schema does not fall through to another module selected by the qualifier. An
ambiguous exact path also does not fall through. Selection rejects invalid,
reserved, syntax-recovered, and duplicate-target imports instead of choosing
the first declaration. The selected schema must be public when it is outside
the primary module. The
[name-resolution contract](../specification/name-resolution.md#explicit-import-aliases)
defines the shared import-selection and quarantine rules. Output chunk lists
compare a named, ordered sequence of complete lowercase hex chunks against
consecutive program-output lines, including empty lists and zero-length chunks.

## Manifest Policy

Case manifests are declarative. They should describe the command, expected exit
status, expected stdout or stderr fragments, and structured JSON expectations.
They must not execute arbitrary shell commands.

Use `stdin` only for protocol-style command input that is part of the fixture,
such as LSP exchanges. Use `[requires]` for host capabilities the case needs,
and `[skip]` for platform-specific exclusions with an explicit reason.

Use `[env]` for fixed environment variables that belong to the fixture. Use
`repeat` when one isolated project should run the same command more than once.
Repeated invocations can check stable stdout, stderr, exit status, JSON, file
results, and other command-visible state changes.

Use `[tools]` for controlled external tool availability owned by the harness.
The implemented keys are `java` and `git`. Java accepts `"missing"`,
`"fake-success"`, `"fake-java-modern-underscore"`, and `"real"`. Git accepts
`"missing"` and `"real"`.
`"missing"` runs the command with an isolated tool path that contains no
launcher for that tool. Java `"fake-success"` installs a harness-owned wrapper
that reports a Java 25-compatible version for `-version` and exits successfully
for other invocations without running arbitrary manifest code. Java
`"fake-java-modern-underscore"` reports the malformed modern version `25_0`
and records an attempted entry launch in `JAVA_MARKER`. `"real"` exposes the
host launcher under the isolated tool path; Java cases that use it should also
declare `[requires] jdk = true`.

Test harness-owned tool setup with harness or runner unit tests. Do not add CLI
cases solely to prove Java launcher setup, because JVM availability and wrapper
mechanics are not Veln command behavior.

JSON output should be parsed and checked semantically by default. Full JSON
equality is reserved for schema smoke tests where exact envelope shape is the
behavior under test.

## Scoped effect fixtures

Deterministic network and time cases install lexical Veln handlers around their
fixture entry. A case containing `fixture_effects.veln` receives a copy of
`examples/test-support/fake_effects.veln` and
`examples/test-support/http2_service_effects.veln` in its temporary project.
The case command lists `fixture_effects.veln` and each shared support source
that the fixture imports as ordinary Veln source inputs. The general fixture
factory creates fresh network and clock state. Its scoped host-network handler
can supply deterministic resolution, connection, stream-I/O, and lifecycle
results while recording the observable operation trace. Outside the
production-loopback fixture mode, an unconfigured resolution request returns
the requested endpoint with the address family selected by the resolver
operation. Production-loopback resolution records its event and fails if that
event cannot be recorded. A case can therefore
install the production `net::system()` handler for `net::IO` and place the
host-network fixture outside it without replacing the production handler.

For abrupt HTTP/2 join cases, choose the scoped host-network fake by the
failure to exercise:

- `http2_abrupt_join_network` returns a transport error on the first stream
  close. In server cases, the first listener close fails abruptly.
- `http2_abrupt_close_network` with `None` raises distinct failures on the
  first stream and listener closes. With a shared task in the plan, the
  first read and the first stream close join that task and rethrow the same
  failure. Use `Rethrow` for a direct rethrow or `RethrowWithDefer(count)`
  to add a distinct diagnostic while the stream close unwinds. Use
  `RethrowInChildWithDefer(count)` to perform that unwind in a child task
  that the close joins. Use `RethrowWithNestedDefer(nested)` to join a
  different failing task while the close unwinds. Use the same task in
  `spawn_shared_shift_with_cleanup` to make its failure an existing note
  on the worker diagnostic. A second defer rejoins the original task during
  the nested unwind and adds a distinct note. The nested-defer cases check
  that the existing note appears once and the new note precedes the listener
  close failure. The later-join control checks that a plain join of the nested
  task does not report the close's new note.

Register `print_http2_attempts` as deferred cleanup inside the `net::system()`
scope to capture service attempts before the owner scope attempts its own
fallback cleanup. The Unix JDI tests in
`crates/veln-cli/tests/toolchain_harness/join_cancellation.rs` reuse the CLI
assertions with four controlled schedules:

- While the worker is incomplete, the scoped fake holds its read at a gate.
  The launcher waits until the service is parked on that worker's future,
  then allows the parent to cancel only the service. It checks that the wait
  throws task cancellation with the worker still pending. In
  `examples/specification/run/http2-service-join-wait-cancellation-json/`, the
  owner-scope trace shows neither a service close nor a later accept.
- Before protected cleanup, the launcher stops the service after it selects
  the worker failure for propagation. The launcher lets the `cancel_main`
  parent cancel that service before resuming it. The launcher confirms that
  the interrupt is pending without invoking code on the service. The fake's
  first stream close must then complete an interruptible rendezvous with the
  parent without another debugger stop. Both the server and reused client
  cases use this schedule.
- During protected cleanup, the launcher stops the server at the stream-close
  entry inside worker-failure cleanup. After the `cancel_main` parent has
  requested cancellation of that service, the launcher checks that the
  service is not interrupted before resuming it. For this schedule and the
  one that cancels before protected cleanup, the trace snapshot runs in the
  parent while the owner scope is still active.
- The observer variant uses the fixture at
  [`http2-service-abrupt-join-observer-json`](../../examples/specification/run/http2-service-abrupt-join-observer-json/).
  The launcher stops the waiting observer before its nested join, then waits
  for the service worker to finish with the same failure as the shared task.
  The snapshot must show no service close attempts. The CLI result must keep
  the observer diagnostic without adding related service close failures.

The JDI tests require confirmation that the requested handshake completed.
Run the five tests with
`bash scripts/agent-test -p veln-cli --test toolchain_harness join_cancellation::`
on Unix with JDK 25 or newer.

The HTTP/2 service support
creates fresh operation-trace state and supplies scripted accept, stream I/O,
stream-close, and listener-close outcomes through a scoped `net::IO` handler.
Fake behavior and failure plans live in those support sources. Clock
configuration can provide one wall-clock reading or a comma-separated sequence
of Unix-second readings plus one nanosecond field. The handler consumes a
configured sequence in order and fails an unexpected extra read, which lets a
case check repeated or backwards wall-clock observations without consulting the
host clock.

The production executable uses real host effects when no handler is installed.
Environment variables and system properties do not select fake behavior.
Cases that exercise `process::env` or diagnostic output destinations can still
configure those independent inputs. Host socket tests use real peers and
observable socket operations rather than ambient fake selectors.

## Source-Error Guard

Specification examples reject unexpected source diagnostics unless the manifest
sets `source_errors = "expected"` or the command expectation intentionally
checks a source diagnostic. The failure message includes the diagnostic
locations and identifiers needed to clean the example or mark the source error
as intentional.

For normal `check`, `run`, and `test` cases, the harness does not run an
independent whole-project analysis before the CLI invocation. It asks the real
command process to write a harness-owned source diagnostic artifact for the
copied project and run. The artifact is internal test evidence; it does not
change stdout, stderr, exit status, JSON output, generated files, or command
semantics.

The artifact contains checked diagnostics for the copied project root, not only
for the command-selected source inputs. This preserves the source-error guard
for explicit-input `run` and `test` cases that otherwise analyze only a
selected file before execution. Each repeated invocation writes a distinct
artifact path, so one run or copied project cannot satisfy another run's
guard.

Cases with `source_errors = "expected"` keep the independent guard because some
examples intentionally contain source errors outside the command-selected
slice. `doc`, `fmt`, `lsp`, and `repair` also keep the independent guard until
those commands expose equivalent checked evidence to the harness.

## Analysis Cost Evidence

The duplicate source-error analysis removed from normal `check`, `run`, and
`test` cases was the harness-owned `checked_project_diagnostics` call before
the CLI invocation. The real command now produces the checked diagnostic
artifact that the guard reads. Harness boundary tests verify that a clean
copied project does not satisfy a later dirty copied project, and that a
repeated invocation reads the artifact generated for that invocation after the
copied project changes.

Controlled measurements used the same prebuilt debug toolchain for the direct
CLI invocation and the harness case. Each value below is the median of five
measured runs. The previous measurements recorded the small schema direct run
at 0.43 seconds and the HTTP/2 core toolchain case at 13.56 seconds.

After the artifact guard change, representative debug-toolchain observations
were:

| Workload | Direct CLI | Harness case | Ratio |
| --- | ---: | ---: | ---: |
| Binary schema decode step | 0.40 seconds | 0.47 seconds | 1.17 |
| HTTP/2 protocol core closed JSON | 4.22 seconds | 4.32 seconds | 1.02 |

These observations are local review evidence, not CI failure thresholds.

## Toolchain Analysis Benchmark

Use `scripts/benchmark-toolchain-analysis compare BASELINE_BINARY NEW_BINARY`
when reviewing the bounded toolchain-analysis proposal's controlled benchmark.
The command expects prebuilt CLI binaries. It does not build either binary
during measured runs.

The benchmark covers the small schema, HPACK static codec, HTTP/2 core, HTTP/2
connection, and three generated unrelated fully annotated module-graph
workloads at adjacent doubling sizes. It keeps generated projects in temporary
storage and compares measured-run exit status and normalized functional
output before reporting threshold results. When `--output PATH` is supplied,
it writes deterministic JSON with the exact binary path and command used for
every workload.

The optional toolchain-case overhead comparison needs an explicit command
because it is not part of the CLI binary interface. Set
`VELN_TOOLCHAIN_CASE_COMMAND` to include that workload in a comparison run.
Without that environment variable, the benchmark reports the comparison as
skipped.

## Boundaries

The harness standardizes CLI integration tests. It does not replace parser,
checker, runtime, or formatter unit tests in compiler crates.

Use the language specification when a case needs to decide whether command,
diagnostic, JSON, runtime, or source behavior is correct. Use this page only
for harness organization and assertion policy.
