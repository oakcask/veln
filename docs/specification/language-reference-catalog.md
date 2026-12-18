---
role: specification
authority: normative
specification-coverage: usage=#usage; behavior=#current-contract; limits=#generation-gates
update-when: The language-reference catalog schema, public topic descriptors or selected examples, grammar or typing projection inputs, embedded build output, digest transcript, Markdown renderer, MCP publication, build generation, or executable catalog evidence changes.
---

# Language Reference Catalog

The language-reference catalog is a build-generated, transport-independent schema-v1
JSON artifact generated from implemented Veln authorities. The MCP server
publishes deterministic Markdown resources rendered from this embedded
artifact. MCP documentation search uses the embedded catalog as specified by
[MCP Workspace Projects, Resources, And Navigation](mcp.md#documentation-tools).
Search pagination and plugin packaging remain outside the current behavior.

## Usage

Consumers read the embedded catalog through `veln-language-reference`;
MCP clients discover its index and topic resources through `resources/list`
and retrieve a listed URI with `resources/read`.

Build `veln-cli` normally to regenerate and embed the reference. SWI-Prolog
(`swipl`) must be available during the build; the installed binary does not
require it or a repository checkout. To inspect the rule-derived grammar, run
`swipl -q -s docs/specification/source-surface-executable.pl -- --grammar`.

## Current Contract

The product package `crates/veln-language-reference` owns the runtime catalog
and Markdown renderer. Its build script generates the schema-v1 JSON catalog,
catalog digest, and Markdown digest under Cargo's `OUT_DIR`. Generated files
are not tracked in Git. Missing inputs, missing SWI-Prolog, invalid grammar,
or invalid catalog content fail the build; generation never falls back to
an older artifact. The MCP runtime consumes embedded bytes without reading
repository files or running Prolog.

The build tracks generator source, the executable grammar and its exporter,
the typing specification directory, and specification example inputs, including file additions and removals.
Compiler-owned token changes rebuild the generator through Cargo dependencies.
Example source selection is explicit in topic descriptors. Repository tests
independently verify each displayed file against its executable case manifest;
the product build does not depend on the repository case harness.

The artifact has `schema_version` `1` and `generator_contract_version` `3`.
Its topic identifiers are `lexical-structure`, `modules-imports-packages`,
`declarations-aliases`, `expressions-patterns`, `types-inference-constructors`,
`effects-handlers`, `contracts`, `schemas`, `holes`, and `tests-docs-doctests`.
Each topic has validated descriptor text, normalized set-valued fields,
validated related-topic identifiers, selected executable grammar productions,
and selected displayed source files from specification case command inputs.
The `modules-imports-packages` topic selects the explicit import-alias
productions as well as module paths and optional package sources. Its descriptor
distinguishes the local qualifier from the imported target identity and routes
the detailed collision and visibility rules to the current source and
name-resolution specifications.
The `declarations-aliases` topic projects `type_decl` with zero or more
`type_variant` entries, so the published grammar admits a named type declaration
with no constructors. It also projects typed module `let` declarations and
function declaration binder lists. Ordinary function type binders precede an
optional final effect-row binder. The topic states that parsing retains binder
names and spans, lowering and the AST wire form preserve them, formatting emits
the canonical list, and semantic analysis gives them declaration-owned rigid
scope while rejecting visible-type shadowing. It routes call instantiation
to the `types-inference-constructors` topic. It also
states typed module-value finite-data initializer checking, same-module and
imported lookup, package-aware visibility, dependency-cycle validation across
package sources, checked-core and typed-IR identity preservation, and runtime
materialization of finite data without invoking user code. The selected
formatter example demonstrates the accepted private and public source forms.
The execution specification and its checked run case own runtime observations.
The `expressions-patterns` topic projects both `defer Expr` and newline-delimited
`defer` blocks and states their shared deferred evaluation, unit-result,
binding-snapshot, and unwind contract. The source-surface and execution
specifications own those rules; the chosen form remains visible in canonical
formatting. The same topic publishes the unit-only optional-final-`else`
contract and the nonempty direct-branch-body grammar. It publishes lexical
and cleanup scope, body-tail results, and branch-local binding boundaries, and
selects executable conditional examples with separate trace support sources. The [conditional source contract](source-surface.md#conditional-expressions),
[type rules](types.md#inference-rules), and [execution specification](execution.md)
own branch typing, selection, no-op fallback, and cleanup behavior. The generated
catalog and rendered-resource digests include that descriptor text, example,
and the updated complete grammar. The same topic explains
[constant integer divisor admission](types.md#constant-integer-divisor-admission),
including the requirement for established `Int` operand types. It includes
`examples/specification/check/integer-zero-divisors-human/main.veln`
to illustrate static rejection. The same case also checks `recovery.veln`,
which is not selected for publication in this topic.
It distinguishes executable expressions from
[module immutable value initializers](types.md#module-immutable-value-initializers),
which retain only the literal-zero remainder check for divisors.
The `contracts` topic distinguishes this ordinary-expression check from the
[literal-zero remainder rule](contracts.md#predicate-usage-and-validation)
for contracts and hole `satisfy` predicates.

The `types-inference-constructors` topic includes the complete generated
[typing rule view](typing/README.md) as its final `body` entry. Run
`swipl -q -s docs/specification/typing/typing-executable.pl -- --rules`
to inspect the same Markdown. The entry preserves the output bytes including
the final LF. Each heading identifies a rule; the premises appear above
the line and the conclusion below it. The view describes only the modeled
judgments. An unsupported input is not a rejection, and agreement on bounded
inputs does not prove compiler equivalence. A failed or empty projection
stops generation. Changes to the rules affect both catalog and resource digests.

The `types-inference-constructors` topic publishes source-loaded cross-module
and cross-package explicit generic direct calls with complete type arguments,
including declarations with an inferred effect row. Declarations without an
effect-row binder also support expression-local omitted-argument inference and
pending monomorphic local completion. The topic publishes fixed substitutions,
rigid definition and recursive-group checking, and shared JVM execution without
runtime type arguments. Its descriptor explains that rejected calls preserve
incomplete monomorphic locals and their transparent local aliases, while
retaining independent argument diagnostics. Rejection restores shared outer-local
facts even when an alias introduced inside an argument block was completed by
a successful nested call. Successful enclosing calls retain compatible outer
completion without exposing block-local bindings. This preservation includes an
unresolved type argument whose binder is unused in the signature. Recursive
groups include executable-contract dependencies, known function-value arguments,
monomorphic aliases, and statically selected handler operations, but not
unselected operations or lexically shadowed names. Grouped qualified contract
callbacks and explicit import aliases retain the selected declaration identity;
contract parameters and `ensure` result bindings keep their shadowing scope.
Literal contents and record field names do not add function dependencies.
Explicit substituted results participate in ordinary operator typing without
an expected result annotation
and in existing private monomorphic signature inference. Concrete effects remain
required through private wrappers and on invocation of transported callbacks.
Qualified names, complete written import paths, and module import aliases that
select a visible declaration in the caller's package or a source-loaded
dependency package remain direct calls to that declaration, not to a similarly
spelled host operation or consumer-owned namesake. Imports, package exports,
visibility, and lexical value shadowing remain required. Dependency instances
link to the owning declaration's shared body without concrete specialization.
Retained type-argument text preserves lexical word boundaries.
The topic explains contextual projection, complete lower joins, upper meets,
invariant equality, function-input polarity, immediate ambiguity, and unchanged
monomorphic locals after rejected inferred calls. Matching invariant structural
holes complete from independent equal contributions in either order without
widening concrete conflicts. Partially inferred list elements and `?`
propagation retain independently known sibling and value types. Typed parameters,
locals, and constructors can supply lower bounds. A diagnostic recovery type
that depends on a refused constant integer divisor cannot supply a
[generic argument bound](types.md#inferred-generic-direct-calls).
Independent argument bounds, including from a clean field of a refused record,
can still provide context without admitting a call that requires a refused value.
A provisional singleton or record-width candidate does not fix the context for
a later independent contribution;
all lower bounds still participate in the join. Explicit type
arguments and complete expected-result projections remain fixed and reject
incompatible bounds. Completing a monomorphic local inside an argument block
preserves the enclosing generic result type and does not hide unrelated errors.
The selected composite check example demonstrates invariant and list completion,
nested calls completed
by independent `?`-propagated hints, and singleton and record-width joins between
typed parameters and propagated bounds in either argument order. It compares
those joins with explicit instances and complete result annotations. Its run
companion observes concrete block results and left-to-right, once-only argument
effects.
Completed inferred results
also supply private monomorphic signatures and unannotated numeric operands.
The topic distinguishes returning a callable from invoking it: branches and
blocks preserve its complete callable type, including when a monomorphic
lexical factory returns it. Calling that factory requires the factory's own
effects, not those of the returned callback. The topic also explains numeric
type retention through pipeline results and `?` propagation. Pipelines supply
the left value as the target's first argument and evaluate it before the
remaining arguments, once each. Its selected reader-boundary example compares
inferred, explicit, and annotated `Float` operands through record destructuring,
branch results, and pipelines. It also observes propagated `Float` values, a
returned callable, lexical factory results, and private callback invocation.
Block and pattern bindings remain local; unresolved generic instances do not
gain a default type. The topic also distinguishes numeric completion of a bare
omitted monomorphic local from an unresolved generic operand: the selected
numeric type can constrain the local, but does not default a generic instance.
The topic also explains the pending-local boundary for an unannotated single-name
local initialized by a source-loaded direct generic call without an effect-row
binder. Every unresolved binder must occur in the result. Later concrete
same-function contexts complete one monomorphic instance shared by transparent
local aliases, not a reusable scheme. Completion validates retained bounds and
argument shapes, preserves already known portions, and leaves pending state
unchanged after rejection. An unfinished binding reports
`type.local_inference_incomplete` with initializer and unresolved-binder
provenance; standalone and unresolved nested calls retain immediate ambiguity.
Its selected pending-local execution example demonstrates independent instances,
source-dependency ownership, cross-module completion, and initializer effects
occurring once before completing contexts, with callback effects on invocation.
It identifies artifact-only cross-package consumption, omitted-argument joint
type/row inference, joint pending locals, and runtime type witnesses as outside
that facility. Its selected execution examples demonstrate independent instances,
nested substitution, Float arithmetic without result annotations, an acyclic contract helper, recursion, ordered evaluation,
same-owner qualified targeting, cross-module and source-dependency declaration
linkage and namesake separation, owner-specific nominal types, private
inference, and effectful callbacks.
The current [explicit](types.md#explicit-generic-direct-calls) and
[inferred type rules](types.md#inferred-generic-direct-calls), together with the
[explicit](execution.md#explicit-generic-call-execution) and
[inferred execution rules](execution.md#inferred-generic-call-execution), own
those contracts.

The topic explains explicit ordinary arguments on joint type/row declarations:
`apply<Int, String>(callback, 42)` fixes the ordinary types and infers only the
row. Its descriptor states empty-row defaults, concrete callback effects,
rigid enclosing tails, row upper-bound checking, and substituted callback result
rows. It distinguishes a declaration's call-bound row from rigid rows inside
written ordinary type arguments. Rejected calls retain independent argument
diagnostics and evaluation effects but publish no tentative result, row,
checked-call instance, local completion, or callee effects. Accepted instances
retain their owner and substitutions through checked lowering and one shared
erased JVM body, with no runtime type or row arguments. The selected
[`joint-call execution example`](../../examples/specification/run/generic-explicit-joint-calls/)
illustrates independent ordinary types, callback invocation and transport,
source-dependency linkage, and once-only left-to-right argument evaluation.
Transparent local and public aliases retain both binder lists for these same
explicit joint calls. Omitted-argument joint inference, joint pending locals,
joint monotype selection, and artifact-only
consumers remain outside this boundary, even for an unused effect binder. The
[joint-call type rules](types.md#explicit-types-with-an-inferred-effect-row),
[effect rules](effects.md#effect-labels),
[diagnostic contract](diagnostics-json.md#diagnostic-families), and
[execution contract](execution.md#explicit-generic-call-execution) own these rules.

The topic also publishes independent monotype function-value selection from
source-loaded fixed-arity ordinary generic declarations without effect-row
binders. Its descriptor explains complete expected callable contexts, including
annotated locals and monomorphic callback arguments, transparent parentheses,
imported declaration ownership, enclosing rigid types, bounded constraints,
concrete invocation effects, and rejection-state preservation. The selected
[`function-value execution example`](../../examples/specification/run/generic-monotype-function-values/)
illustrates independent primitive and structural instances, a callback argument,
and value creation without body execution. Indirect calls use the owning
shared erased body. Incomplete expected function types do not gain pending
selection; joint type/row instantiation and artifact-only consumers remain
outside this boundary. The current
[type rules](types.md#generic-declarations-as-monomorphic-function-values) and
[execution contract](execution.md#generic-monotype-function-value-execution)
own selection and invocation behavior.

The topic also publishes source-loaded ordinary-type public scheme aliases and
re-exports. Its descriptor explains independent explicit and inferred calls,
complete per-use monotype selection, and local scheme preservation through
bare imports, qualified paths, module import aliases, and dependency exports.
Alias names do not replace the terminal declaration's ordered binders, nominal
identity, concrete effects, or shared JVM body. The descriptor distinguishes
same-module private-function access from signature publication eligibility:
an invalid public boundary withholds aliases and re-exports without quarantining
the private function's local signature or a legal neighboring export. Nested
private refinements and quarantined-ADT dependencies retain the existing checks.
It also explains alias-primary refinement diagnostics, related signature and
private-declaration context, and inherited failures without repeated causal
diagnostics. Same-spelled declarations in another package remain independent.
The selected
[`public-alias execution example`](../../examples/specification/run/generic-public-scheme-aliases/)
illustrates dependency-owned direct and selected-value linkage, structural
representations, and ordered effects. The selected
[`publication example`](../../examples/specification/check/generic-public-alias-publication-human/)
illustrates rejected parameter and result exposure with a legal neighboring scheme.
The current [type rules](types.md#public-generic-function-scheme-aliases),
[name-resolution rules](name-resolution.md#value-calls-and-shadowing),
[diagnostic contract](diagnostics-json.md#diagnostic-families),
and [execution contract](execution.md#public-scheme-alias-execution) own those
boundaries. Public chains also retain joint type/row schemes for complete
explicit ordinary calls, including source-loaded package exports. They infer
only the row, preserve independent instances and failure isolation, and use
the original shared body. The
[`joint public execution example`](../../examples/specification/run/generic-joint-public-explicit-aliases/)
illustrates that boundary. Artifact-only consumers, omitted joint ordinary
arguments, joint pending results, and joint monotype selection remain unsupported.

The topic also publishes transparent local scheme aliases, including joint
type/row schemes for complete explicit ordinary calls. Joint alias calls infer
only the row under the explicit joint-call rules above. Parentheses, transitive
aliases, and source-loaded imports preserve independent instances and the
original shared body. The selected
[`joint local-alias execution example`](../../examples/specification/run/generic-joint-local-explicit-aliases/)
illustrates independent type/row instances, imported source owners, inert alias
creation, callback transport, and ordered single evaluation. Joint omitted-argument
calls, pending joint results, and joint monotype selection remain unsupported,
even when the row binder is unused.

For ordinary-only schemes, its descriptor distinguishes `let f = identity`, which
retains the owning scheme, from `let xs = make()`, which retains one pending monomorphic call
result. Direct, transitive, and parenthesized aliases support independent
explicit and inferred calls and complete per-use monotype selection without
first-use freezing. Imported owners, concrete invocation effects, rigid
recursive-group restrictions, and rejection-state preservation remain intact.
The descriptor also explains that independent sibling arguments or the available
expected result can complete a list or record member's monomorphic callable
context within a generic call. This is per-use selection, not aggregate
generalization. Accepted calls retain the callee's concrete effects in either
argument order; rejected selections add no callee effects and retain independent
argument effects. The descriptor distinguishes an unresolved callback selection
from a valid result-only pending initializer. An unselected callback contributes
only fixed binder-free structure, not its declaration-owned binders. Without
independent context it reports immediate ambiguity; a later use of the result
cannot rescue the call or introduce its callee effects. A valid pending call
whose arguments pass checking retains both callee and argument effects at
initialization. The
[`callback-rejection human`](../../examples/specification/check/generic-scheme-callback-effect-rejection-human/)
and [`JSON`](../../examples/specification/check/generic-scheme-callback-effect-rejection-json/)
companions check that distinction at the public effect boundary, while the
[`semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/callback_effect_acceptance.rs)
also cover valid pending calls and rejection-state preservation.
The descriptor also explains callback selection from complete parameter contexts
through `begin` and `if`, including the piped first argument and the remaining
written arguments of a pipeline. Independently inferred nonempty lists can
supply generic argument types without an annotation; empty lists still need
an element context. Accepted calls retain their concrete effects in both forms.
A rejected nested callback selection remains rejected through branches and
non-tail block initializers, even when another result has a concrete type.
Neither rejected call contributes callee effects; independent argument effects
and later independent scheme uses or pending-local completion remain intact.
The descriptor also states that independently inferred locals, monomorphic
aliases, record destructuring, and match payload bindings preserve generic
argument types and accepted invocation effects without requiring annotations.
Match payloads retain the scrutinee's resolved ADT owner and instantiated
arguments; pattern bindings remain arm-local. These bindings do not introduce
schemes or generalize unresolved types. Later uses that complete an initially
incomplete monotype also supply the original binding and its transparent aliases
with the completed generic argument type. The descriptor includes annotation
and known-parameter completion of empty lists, nullary constructors, and pending
call results, without losing accepted invocation effects at public boundaries.
A known parameter can also complete a shared monotype for another argument of
the same call. The descriptor explains that an unannotated stored result retains
that completed type for subsequent generic calls. Both the completing call and
later accepted calls retain their concrete invocation effects through private
wrappers without an extra annotation or a prior completing statement. Static
completion does not repeat initializer evaluation. The
[`same-call completion execution example`](../../examples/specification/run/generic-same-call-completion/)
checks the declared-effect success boundary; its
[`human`](../../examples/specification/check/generic-same-call-completion-effects-human/)
and [`JSON`](../../examples/specification/check/generic-same-call-completion-effects-json/)
diagnostic companions check missing public effects and wrapper-call provenance.
The descriptor also explains completion inside a later argument's block
initializer or match payload, including a block within a match arm. The inner
accepted call uses the completed monotype and retains its concrete invocation
effects through private wrappers. Pattern and block locals remain scoped; the
completion neither creates quantifiers nor repeats runtime evaluation. The
[`region-completion execution example`](../../examples/specification/run/generic-same-call-regions/)
checks the declared-effect counterpart; its
[`human`](../../examples/specification/check/generic-same-call-region-effects-human/)
and [`JSON`](../../examples/specification/check/generic-same-call-region-effects-json/)
companions check missing public effects and wrapper-call provenance.
Rejected enclosing calls leave no tentative completion in those alias groups;
completion does not select unresolved callbacks or specialize function schemes.
The descriptor includes the same later-argument completion for explicit
ordinary-type calls and monomorphic calls with known parameter types, through
direct declarations and local function aliases. A pure outer callee does not
remove accepted inner invocation effects, and rejection still discards tentative
completion. The
[`known-parameter execution example`](../../examples/specification/run/generic-known-call-regions/)
checks ordered single execution; its
[`human`](../../examples/specification/check/generic-known-call-region-effects-human/)
and [`JSON`](../../examples/specification/check/generic-known-call-region-effects-json/)
companions check missing public effects and wrapper-call provenance.
The descriptor also covers row-only argument calls during shared completion:
the solved result, including effects in a returned callback, constrains the
outer instance without requiring an annotation on an incomplete sibling local.
Accepted outer invocation effects and inner argument-evaluation effects remain
required. A callback transported through an ordinary instance, such as
`invoke(id(callback))` with `let id = identity`, supplies its concrete function
type and invocation effects to the separate row-only call. This also works
without an outer call or incomplete sibling local. Returning the callback
preserves its function type without invoking it; an effectful transport still
requires its own effects. Callback-bearing records returned by `if` or
`match` retain their concrete field types and effects under incomplete expected
context, including records transported by a separate ordinary instance in each
branch. Known expected fields still guide branch checking and monotype
selection; they do not replace accepted branch-result evidence. The descriptor
also covers lists of callback-bearing records under partial expected element
types: known context guides checking and monotype selection, while actual
elements determine the concrete joined type. This holds through blocks,
branch-valued records, and sibling monotype completion. Dictionary keys and
values keep the same separation of context and actual evidence; empty
collections still need their component context. Transport effects and the
accepted row instance's declared effects both remain required, even when the
row-only callee does not invoke the callback. A row-free relay returning the
list requires only the transport's effects. The transport retains its concrete
instance through checked lowering and one shared erased body without replaying
evaluation. The list
[`human`](../../examples/specification/check/generic-row-list-effects-human/)
and [`JSON`](../../examples/specification/check/generic-row-list-effects-json/)
companions check public diagnostic spans and related wrapper-call provenance;
the [`declared control`](../../examples/specification/check/generic-row-list-effects-declared/)
and [`execution example`](../../examples/specification/run/generic-row-lists/)
check acceptance and ordered single transport evaluation. Complete
explicit ordinary type arguments preserve the same boundary. Enclosing rigid
rows remain rigid rather than becoming empty substitutions. Rejected row
constraints or non-row arguments publish no partial result, tentative local
completion, or rejected callee effects. Separate
ordinary-type and row-only call instances do not enable joint type/row
instantiation of one declaration. The row-argument
[`human`](../../examples/specification/check/generic-row-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-row-argument-effects-json/)
companions check the public effect diagnostic and wrapper-call provenance; the
[`declared control`](../../examples/specification/check/generic-row-argument-effects-declared/)
checks acceptance with both effects declared. The
[`nominal callback example`](../../examples/specification/check/generic-row-callback-nominal-json/)
checks that a user-defined operation's effect also survives callback transport
into a row-only invocation.
The descriptor also states that a valid `perform` argument supplies its declared
operation result type during shared completion, including inside an argument
block or list. Annotating an otherwise incomplete sibling local does not change
the accepted instance or remove either the operation effect or the callee's
concrete invocation effects. Operation owner, import, and visibility rules
remain in force. Invalid operation arity or argument types reject the enclosing
call without committing tentative local completion or rejected callee effects;
independent argument effects remain required. The perform-argument
[`human`](../../examples/specification/check/generic-perform-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-perform-argument-effects-json/)
companions check the public effect boundary and wrapper provenance, and the
[`declared control`](../../examples/specification/check/generic-perform-argument-effects-declared/)
checks acceptance with both effects declared. The operation-error
[`human`](../../examples/specification/check/generic-perform-argument-errors-human/)
and [`JSON`](../../examples/specification/check/generic-perform-argument-errors-json/)
companions check the arity diagnostic's count facts and declaration note,
argument type mismatch, and preserved local completion.
The descriptor also publishes operation parameter contexts in the other
direction: `perform Consume::take(call(id, []))` selects an ordinary instance
and callback monotype from `Consume::take(value: Vec<Int>) -> ()`. A block
returning the argument call retains that context. Known operation parameters
also complete shared locals for later argument regions. Rejection publishes
no tentative completion or accepted generic argument instances. The selected
instance retains its owner and concrete types through checked lowering and
uses the shared erased body without repeated evaluation. Handling `Consume`
does not remove an argument call's unrelated invocation effects. The
[type rules](types.md#inferred-generic-direct-calls),
[effect rules](effects.md#effect-labels), and
[diagnostic contract](diagnostics-json.md#diagnostic-families) own these
boundaries. The operation-context
[`human`](../../examples/specification/check/generic-perform-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-perform-context-effects-json/)
companions check missing public effects and wrapper provenance; the
[`declared control`](../../examples/specification/check/generic-perform-context-effects-declared/)
and [`execution example`](../../examples/specification/run/generic-perform-context/)
check the accepted boundary and once-only argument calls.
The descriptor publishes the same contextual selection for handler construction
parameters: `answer(values: Vec<Int>)` selects the ordinary instance and callback
at `Int` in `handle body() with answer(call(id, []))`, including a block argument.
The handled body's result type does not replace those parameter contexts.
Accepted construction can complete shared monomorphic locals for sibling
arguments, later entries, and the handled body without exposing block locals.
Rejected construction exports no tentative completion or contextual instance;
independent argument effects remain required. The descriptor states that
ordinary arity or type errors retain a resolved handler's effect mask and
declaration effects during checking. In the
[ordered effect calculation](effects.md#ordered-handler-applications),
required-input divisor refusal removes both, whereas surplus-only divisor
refusal leaves them intact. Wrong construction arity reports
`core.call_arity_mismatch` at the handler path with count facts and a declaration
note. Handler owner, import, visibility, and companion access still apply.
Selected instances retain their concrete types and owner through checked
lowering and use the shared erased body. Construction arguments run once,
left to right, before entering that handler, which does not discharge their
effects. The handler-context
[`human`](../../examples/specification/check/generic-handler-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-handler-context-effects-json/)
companions check missing public effects and private-wrapper provenance; the
[`declared control`](../../examples/specification/check/generic-handler-context-effects-declared/)
and [`execution example`](../../examples/specification/run/generic-handler-context/)
check acceptance and ordered, once-only evaluation. The handler argument-error
[`human`](../../examples/specification/check/generic-handler-argument-errors-human/)
and [`JSON`](../../examples/specification/check/generic-handler-argument-errors-json/)
companions check the arity diagnostic and related declaration context. The
[effect rules](effects.md#effect-labels) and
[execution contract](execution.md#local-scheme-alias-execution) own these boundaries.
The descriptor also publishes constructor-pattern scrutinee and schema encode
input contexts. A `Present(42)` arm can select `Maybe<Int>` for a generic
scrutinee call, while a schema's declared input record can select an ordinary
instance in an input member. A block returning the input retains the same
concrete invocation effects. Neither the match arms' result type nor the
schema operation's result supplies that input context. These contexts reach
calls inside constructor payloads using the resolved owner and instantiated
payload types, including a payload returned by a block. Outer construction is
pure, but evaluating the nested call still requires its concrete effects.
A monomorphic variadic consumer supplies its element context to every supplied
variadic argument, including after fixed parameters and through a monomorphic
consumer alias. A row-polymorphic consumer uses its admitted row substitution
for those argument contexts. Nested ordinary instances retain their own concrete
effects even when the consumer is pure; neither variadic packing nor outer
construction repeats evaluation. This does not enable ordinary-type generic
variadic declarations or joint type/effect inference. Accepted completion
remains available to later uses of shared monomorphic locals without exposing
block locals. Pattern payloads retain the scrutinee's actual instantiated
types even when the pattern context is partial. Ambiguous or unresolved
patterns do not supply a concrete instance; rejected inputs export no tentative
completion, while independent expression effects remain required. Schema owner,
imports, and visibility remain authoritative. These are ordinary per-use
instances, not generalized inputs or joint type/effect inference. The
[type rules](types.md#local-generic-function-scheme-aliases) and
[effect rules](effects.md#effect-labels) own contextual selection. The
input-context
[`human`](../../examples/specification/check/generic-input-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-input-context-effects-json/)
companions check missing public effects and wrapper-call provenance; the
[`declared control`](../../examples/specification/check/generic-input-context-effects-declared/)
and [`execution example`](../../examples/specification/run/generic-input-context/)
check acceptance and inert alias creation followed by once-only execution of
the shared erased owner.
The descriptor also states that `encode`, `decode`, and format-neutral
`validate` contribute their declared result types during shared monotype
completion, including inside argument blocks, lists, and records. An enclosing
parameter context does not invent those results or bypass input and offset
checking. Schema owner, import, visibility, and companion access remain in
force. Accepted inferred, explicit, and monomorphic direct or local-alias calls
retain their concrete invocation effects regardless of a sibling local's
annotation. Invalid inputs or a rejected enclosing call publish no accepted
enclosing instance, tentative local completion, or rejected callee effects;
independent argument effects and later independent completion remain intact.
The schema-argument
[`human`](../../examples/specification/check/generic-schema-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-schema-argument-effects-json/)
companions check the public primary span and wrapper-call provenance, while the
[`declared control`](../../examples/specification/check/generic-schema-argument-effects-declared/)
checks acceptance with the invocation effect declared.
The current
[type rules](types.md#inferred-generic-direct-calls),
[monotype selection rules](types.md#generic-declarations-as-monomorphic-function-values),
and [effect rules](effects.md#effect-labels) own these contextual boundaries.
The selected
[`local-alias execution example`](../../examples/specification/run/generic-local-scheme-aliases/)
illustrates independent primitive, record, ADT, and callback instances,
owner linkage, pure alias creation, and ordered single evaluation. Joint
schemes and joint monotype selection remain outside those ordinary-only
selection rules, including when the scheme comes from a public re-export.
Public re-exports support explicit joint calls under the joint alias rules above;
artifact-only consumers and new quantification through evaluated initializers or
aggregates remain excluded.
The current [type rules](types.md#local-generic-function-scheme-aliases) and
[execution contract](execution.md#local-scheme-alias-execution) own this boundary.

The same topic includes the executable productions
for variant-refinement type text. Every alternative requires an uppercase
final segment. A non-generic alternative also requires an uppercase base leaf.
An alternative with type arguments retains any `TypePath` before those
arguments, so semantic analysis can diagnose and recover an invalid-cased
generic base. Its descriptor publishes the current
singleton and finite-set identity, subset assignability and direct widening,
complete record and function assignment, checked source-ADT parameter variance,
covariance for every argument of the compiler-owned immutable `Option<T>`,
`Result<T, E>`, `List<T>`, `Vec<T>`, and `Dict<K, V>` constructors, aggregate
and control-flow joins, recursive context-free joins and meets through checked
covariant and contravariant source-ADT arguments for local and imported
declarations, exact admission for invariant and irrelevant arguments, recursive
joins through every argument of same-constructor compiler-owned immutable
types, complete identical-field record joins that recursively join corresponding
fields, contributed record-width selection after shared-field compatibility
validation and without synthesized shapes,
structural function joins that meet inputs and join results, concrete effect-set
unions without symbolic effect-row synthesis, contributed-candidate fallback,
retention of compatible unresolved contributions, and transactional exclusion
of structurally inadmissible, exact-argument-rejected, or diagnostically failed
contributions,
constructor generic argument constraints collected from direct and nested
parameter occurrences, with record and result positions preserving polarity,
function inputs reversing it, and resolved named arguments composing it with
checked parameter classifications; positive occurrences add lower bounds,
negative occurrences add upper bounds, invariant occurrences require equality,
and irrelevant occurrences add no constraint,
and describes how an unrefined compiler-owned immutable join supplies
argument-specific context to a later context-dependent expression without
re-resolving an earlier expression that emitted a diagnostic. It also covers
rejected contributions leaving still-unknown arguments of omitted locals and
their direct aliases unconstrained, and
incomplete nested refinements blocking only their affected arguments,
including an empty collection used as a later dictionary key or value, or a
payload-carrying constructor whose payloads leave a generic argument
unknown, and exact admission for invariant or irrelevant source-ADT arguments
or unavailable variance metadata,
stable match-path narrowing, runtime erasure,
transitive alias-qualified identity and presentation, complete-domain alias
reconciliation, generic payload propagation across alias-qualified constructor
and pattern boundaries, recursive visibility at public-signature, public
module-value-annotation, and public-ADT-payload boundaries, including private
named types in public module value annotations, transitive publication
quarantine, focused mixed-union base failure, invalid-signature quarantine,
and the qualified-value boundary. Qualified, multi-segment references to
available module immutable values are stable match roots. Direct and
explicit-import-alias paths share refinement when they select the same
package-aware declaration. A local initialized only from that value shares the
declaration identity, and transitive locals preserve the same finite feasible
domain. Ordinary record-field paths extend that root with a distinct field
sequence. Compatible annotated locals retain the declaration's feasible field
domain while presenting their written field type outside refined arms.
Matching the declaration, a rooted local, or a rooted field path refines every
reference to the same place for the current arm.
Availability follows ordinary lookup, including private target values read by
their exact test companion; inaccessible, unavailable, ambiguous, and missing
paths do not become roots.
Different owner packages, roots, and field sequences remain independent.
Calls, indexing, constructed records, and other computed expressions do not
become module-value field roots.
The selected examples demonstrate refined call typing, complete structural and
source-ADT variance assignment, source-ADT and compiler-owned covariant
inference, nested constructor generic constraint inference, bounded structural
function inference, identical-field and
record-width structural inference, failed-contribution preservation,
control-flow result joins, alias-qualified identity and
presentation, generic alias boundaries, structural visibility, publication
quarantine, and qualified module-value match refinement. The
current type and source specifications remain authoritative for those
behaviors and the accepted source forms, including malformed-form boundaries.
The `contracts` topic selects the function-contract, schema-validation, and
schema-field predicate entry productions. The complete grammar distinguishes
function contracts and hole `satisfy` predicates, which admit integer `%`,
from schema predicates, which do not. The current contract, hole, type, and
source-surface specifications remain authoritative for predicate typing,
validation, execution, and nesting limits.
The complete grammar also publishes the three implemented handler-expression
forms. `single_handle` accepts one handler application without a closing `end`.
Its body remains one expression when `delimited_nls` occurs before `with` while
an outer grouping delimiter remains open and no expression block opened during
collection of that handled expression remains open. An enclosing function,
test, or direct `defer` body is outside that collection and does not block the
continuation; an ungrouped newline or a newline inside an expression block
opened within the handled expression does not continue the short form.
`expression_handle` accepts an expression followed by
a terminated, nonempty handler-entry list, including a grouping-delimited
newline before `with`. `block_handle` accepts a body followed by the same list.
`handler_entries` requires newline-separated applications, commas between
entries, and permits one final comma. `handler_application` permits
`delimited_nls` between its member path and opening `(`. This allows a grouped
short handler application to break after its name; an ungrouped application
or an entry in a terminated handler list requires `(` on the name's line. The
`effects-handlers` topic selects those productions beside the effect and
handler declaration productions. Its checked examples cover single-handler
nesting and ordered terminated expression and block forms. The current
source-surface, effects, formatting, and execution specifications own the
complete multiple-handler behavior and limits.
The `schemas` topic selects explicit decode, encode, and runtime-validation
expression productions in addition to schema declarations and fields. The
runtime-validation production is `validate MemberPath from Expr at Expr`; the
current source, type, execution, and diagnostic specifications own its
resolution, result, failure, record, standard-container, and regular recursive
source-ADT payload traversal boundaries, plus the instantiation-changing
recursion limit.
The expressions-and-patterns topic identifies lexical cleanup forms as a
static, tooling, and executable surface. Its body states that checked core,
typed IR, and the JVM backend preserve registration-time captures and run
cleanup in reverse registration order. During exceptional exit, cleanup
registrations and handler frames unwind in reverse lexical order. Existing
failures remain primary, and attached cleanup failures retain execution order.
The [run JSON specification](run-json.md#envelope) distinguishes structured
related notes from failures preserved only in captured stderr. Task
cancellation completes cleanup before it is reported complete.

The lexical topic includes the complete output derived from the recognition
rules in `source-surface-executable.pl`. The exporter reads source terms before
DCG expansion and follows dependencies from `parse_source_text/1`, including
lexical rules, structural-newline classification, and ordinary helper predicates.
It does not execute the inspected source while extracting rules. Selected grammar
blocks refer to predicate-derived production identifiers in that same output.

Rule parameters, clause order, cuts, guards, and explicit input/rest clauses
remain visible. `epsilon` denotes an empty sequence, `commit` a cut,
`guard{...}` a condition, and `native{...}` an explicit difference-list clause.
Helpers use `predicate_<name>_<arity>` identifiers; grammar calls to these
helpers supply implicit input/rest arguments. Literal token spellings are
obtained from the recognizer's lexical rules. The result is an extended grammar
view, rather than a claim that plain context-free BNF captures every condition.
Unknown calls or missing dependencies fail extraction instead of dropping a
condition. No separately authored grammar right-hand sides are maintained.

Keyword and punctuation tables come from compiler-owned public token records.
Every compiler-owned public fixed-spelling token appears in the catalog
projection. The embedded artifact publishes `for` as the handler-declaration
separator and as a public keyword; `handles` is absent from the public keyword
projection.

The digest is lowercase SHA-256 over this transcript:

```text
ASCII "veln-language-reference/v1\0"
u64be(canonical artifact byte length)
canonical artifact bytes
```

Canonical artifact JSON has lexicographically ordered object keys, no
insignificant whitespace, and one terminal LF. Catalog-owned text is NFC with
LF line endings. Set-valued catalog fields are sorted after normalization.
Selected source text is copied from selected specification case source inputs
with newline normalization only.

## Generation Gates

Generation fails before embedding output when a descriptor contains an
invalid or duplicate topic identifier, empty required metadata, duplicate
normalized set values, a missing or self-referential topic relation, an
unknown or duplicate grammar production, a non-repository-relative example
case or file selector, an empty displayed-file set, or an unreadable selected example file. Independent repository tests reject
displayed files that are not selected source inputs of their executable cases.

The generated bundle excludes repository provenance, proposal material,
maintenance commands, build paths, timestamps, and compiler binary versions.
Development documentation that is not a selected source authority does not
affect the artifact or digest.

## Markdown Resources

The deterministic Markdown renderer consumes only the embedded catalog artifact
and digest. It renders one index resource and one topic resource for each
embedded topic. The index contains the `Veln Language Reference` heading and one
link plus summary for every topic in catalog order. Each topic resource
contains the title, summary, body paragraphs, selected grammar blocks,
selected examples and displayed file source text, keywords, and related-topic
links derived from the embedded catalog. The lexical topic also publishes the
complete grammar, including transitive helper definitions and conditions.

Resource URIs use the embedded digest:

- `veln-doc:///language/snapshot/<digest>/index`
- `veln-doc:///language/snapshot/<digest>/topic/<topic-id>`

Each rendered resource is complete Markdown with media type
`text/markdown; charset=utf-8` and is at most `262144` UTF-8 bytes. The
build rejects resources exceeding the size limit before embedding them.
Rendered resources do not include repository paths, proposal material,
maintenance commands, timestamps, build paths, or compiler binary versions.

## Verification

The catalog validation tests are in
`crates/veln-language-reference/src/tests.rs`.
The generation tests in `crates/veln-language-reference/src/tests/generation.rs`
verify embedded output against generation from actual recognition rules,
determinism, input sensitivity, and size rejection. They compare the embedded
typing view byte for byte with an independent invocation of `--rules` and
check that the rendered types resource includes the view exactly once.
The rendering tests in `crates/veln-language-reference/src/tests/rendering.rs`
check Markdown resources and publication boundaries. Independent tests in
`crates/veln-language-reference/src/tests/example_authority.rs`
check that displayed files are executable case inputs.

Run `cargo test -p veln-language-reference` for these boundaries. Run
`node workflow-scripts/check-source-surface-executable.mjs` for accepted and
rejected grammar fixtures and projection tests. The projection tests cover
parameters, conditions, cuts, mixed DCG and explicit clauses, transitive
helpers, source mutations, determinism, and extraction failures.
The `test--language-reference-catalog` workflow runs the generator and
projection tests. The source-surface workflow checks recognition fixtures and
accepted toolchain sources. These checks exercise representative agreement
between the executable specification and hand-written parser; they do not
prove complete equivalence for all possible inputs.

Catalog content changes produce new snapshot URIs. Clients discover the
current URIs through the published topic tools; they must not hard-code a
snapshot digest in agent instructions. The
[agent language routing policy](agent-language-routing.md) explains source
selection and the distinction between executable checks and agent review.
