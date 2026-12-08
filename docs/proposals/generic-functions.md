---
role: proposal
update-when: Generic function binder syntax, rigid body checking, call instantiation, function alias polymorphism, type and effect inference, public interface retention, lowering feasibility, or generic function acceptance decisions change.
---

# Generic Functions

Extend generic functions with omitted-argument joint type/row inference,
joint public scheme aliases and monotype selection, artifact-only consumers,
and remaining tooling support. Joint local schemes with complete explicit
ordinary calls are current behavior, not remaining proposal work.
This proposal is a Ready implementation target. Q1–Q9 have first-delivery
decisions or explicit exclusions and an identified
[implementation approach](#implementation-approach). The semantic, tooling,
artifact, and backend outcomes below describe the remaining work. The current
[type rules](../specification/types.md#explicit-generic-direct-calls) own
source-loaded explicit direct-call instantiation across modules and dependency
packages, including joint declarations with explicit ordinary arguments and an
inferred effect row, rigid definitions, and recursive-group restrictions. The
[inference rules](../specification/types.md#inferred-generic-direct-calls)
own omitted-argument direct calls and ordinary-type pending-local completion.
The [monotype selection rules](../specification/types.md#generic-declarations-as-monomorphic-function-values)
own complete expected-type selection of source-loaded declarations as ordinary
function values and their indirect execution. The
[local scheme alias rules](../specification/types.md#local-generic-function-scheme-aliases)
own transparent source-loaded local aliases, including joint type/row schemes
with complete explicit ordinary calls. Ordinary-only schemes also support
inferred instances, pending call-result completion, and per-use monotype
selection. The [public alias rules](../specification/types.md#public-generic-function-scheme-aliases)
own source-loaded ordinary-type public alias chains and re-exports, including
independent instantiation and monotype selection through package exports. The
current [execution rules](../specification/execution.md#explicit-generic-call-execution)
own their shared JVM body, representation, and evaluation behavior. The current
[source-surface specification](../specification/source-surface.md#function-declaration-binders)
owns declaration parsing and formatting behavior.

## Purpose and current boundary

Generic source ADTs can describe containers and recursive structures, but users
also need reusable functions that transport and transform their payloads.
Writing an `Int` and a `String` version of the same structural operation makes
that abstraction depend on concrete element types.

The current [type specification](../specification/types.md) defines generic
constructor inference, variance, variant refinements, and monomorphic local
inference. Private function inference for functions without ordinary binders
requires concrete types and can use same-module call-site facts. It does not
publish a rigid parameter owned by a caller into a helper's monomorphic
signature. Functions with ordinary binders require complete parameter and
return annotations and do not receive private signature inference. This
inference is not universal quantification.
The current
[source grammar](../specification/source-surface.md#function-declaration-binders)
accepts and retains ordinary function type binders followed by an optional
effect binder. It formats those declaration binders canonically and rejects
unsupported declaration forms. The linked source-surface specification owns
malformed-list parsing and syntax-tree recovery. The current
[diagnostic contract](../specification/diagnostics-json.md#diagnostic-families)
owns the observable diagnostic identifiers, ordering, and primary spans.
The current [type specification](../specification/types.md#usage-and-annotations)
owns declaration-local rigid binder identity, scope through signatures, body
annotations, and executable contracts, unresolved-name isolation from
inaccessible declarations, schema and ADT scope boundaries, qualifier-first
named-type lookup, and owner-scoped visible-type shadow rejection. The current
[diagnostic contract](../specification/diagnostics-json.md#diagnostic-families)
owns the resulting unresolved-name and shadow-classification records.
Explicit binders also take precedence over the embedded standard package's
temporary compatibility names. Source-loaded direct calls with complete explicit
ordinary arguments instantiate independently, including visible cross-module
and dependency-owned functions selected by complete import paths and module
import aliases. This includes the existing package export boundary; it does
not serialize schemes or support consumers of compiled artifacts alone. Their
concrete results participate in existing private monomorphic inference, and their
concrete effects remain required through private wrappers. Omitted ordinary
arguments also resolve within one expression under the current
[inference rules](../specification/types.md#inferred-generic-direct-calls).
Direct ordinary-type initializers can also complete from later local contexts
under those rules. Complete expected monotypes also select independent ordinary
function values from source-loaded declarations, including imported owners.
Transparent ordinary-type local and public aliases retain the source-loaded
scheme and use these same call and monotype-selection rules. Artifact-only
consumers, omitted-argument joint inference (including local aliases), joint
pending locals, joint public scheme aliases, and joint monotype selection remain
planned.
The
[effect specification](../specification/effects.md#effect-labels) already
supports one declared effect-row parameter and call-specific substitution.

## Proposed baseline

The baseline supports rank-one parametric polymorphism. A *type scheme* is a
function signature with universally quantified type parameters. A *monotype*
has no universal quantifier, though it can mention rigid parameters belonging
to an enclosing generic declaration. Rank one means that quantifiers belong to
the outer declaration or supported alias binding, not inside ordinary callback
parameters, record fields, or container element types.

The initial scope is ordinary fixed-arity functions with explicit type
parameters and complete parameter and result annotations. It includes direct,
qualified, imported, and indirect calls after instantiation. Functions without
type binders retain the existing inference rules. Adding generic functions does
not infer universal parameters for previously monomorphic private functions.

Type classes, inferred operator constraints, higher-kinded parameters,
higher-rank callback types, and polymorphic recursion are outside the baseline.
The [first-delivery decisions](#first-delivery-decisions) cite the current
source syntax and define planned inference, runtime representation, and
explicit extension boundaries.

### Non-direct and joint instantiation

Independent source-loaded direct instances, expression-local contextual
inference, and ordinary-type pending locals belong to the current
[type rules](../specification/types.md#inferred-generic-direct-calls). Remaining
work extends those inference boundaries under [Q3](#q3-context-and-local-completion)
to joint ordinary-type/effect-row instances, including their public and local
aliases, under [Q5](#q5-type-and-effect-substitution). These extensions must retain the current
bounded constraint selection and rejection-state preservation rules rather
than introduce defaults or first-use specialization.

### Function values and aliases

Transparent source-loaded ordinary-type local aliases, their independent
explicit and inferred calls, and complete per-use monotype selection belong to
the current [type rules](../specification/types.md#local-generic-function-scheme-aliases).
Source-loaded ordinary-type public re-exports and their imports also belong to
the current [public alias rules](../specification/types.md#public-generic-function-scheme-aliases).
The current local rules also retain joint ordinary-type/effect-row schemes
for complete explicit ordinary calls. Remaining alias work adds joint public
schemes, omitted-argument joint local calls, joint monotype selection, and
artifact-only consumers. Monotype selection must not change subsequent uses.
Higher-rank callbacks remain outside this baseline.

The extensions retain the current no-generalization boundary: evaluated
initializers and aggregates do not acquire quantifiers. The limited preservation
rule follows the use-by-use benefit of
[Haskell generalization](https://www.haskell.org/onlinereport/haskell2010/haskellch4.html#sect4.5.2)
and the shared-state concern illustrated by
[OCaml's value restriction](https://ocaml.org/manual/5.3/polymorphism.html#ss%3Avalrestriction).

### Recursion, effects, and public interfaces

The current type and execution specifications own rigid recursive groups,
concrete-effect preservation, and shared bodies for explicit and inferred
direct calls, completed ordinary-type pending locals, and complete monotype
function values, transparent local schemes with explicit joint calls, and
ordinary-only public schemes. The remaining inferred joint, joint public-alias,
joint monotype-selection, and artifact-only forms must preserve
those restrictions. [Q5](#q5-type-and-effect-substitution) specifies the joint
ordinary-type/effect-row extension; ordinary type parameters do not stand for
rows.

Aliases, imports, generated documentation, and tooling must preserve binder
scope and scheme structure. Public visibility checks continue through
instantiated type arguments. Exported interfaces cannot contain an unbound
type variable, a recovery unknown, or an inaccessible nominal type.
The existing proposal for
[contract-bearing callable types](contract-bearing-callable-types.md) remains
a separate design; this proposal does not establish generic proof abstraction
or verified callable contracts.

## Planned acceptance and verification

The table is an acceptance model for future implementation, not a claim that
the current toolchain accepts these programs. The decisions below fix the
expected outcomes and verification destinations. Executable acceptance
evidence belongs to implementation and is not a prerequisite for Ready.

| Input or boundary | Required observation | Planned verification |
| --- | --- | --- |
| Failed omitted-argument joint instance or joint public-alias instance followed by a valid different instance | Failure leaves no tentative type or effect facts in the later call or enclosing local. | Recovery/state-preservation tests. |
| Scheme-preserving re-export and artifact-only consumer | Retain the scheme, nominal identities, visibility, and independent instances across modules/packages. | Import and public-interface cases. |
| Callback with concrete effects in omitted-argument joint inference or a joint public scheme alias | Retain concrete effects and rigid enclosing tails; commit or discard both substitutions together under Q5. | Effect-signature tests and boundary diagnostics. |
| Generated docs, hover, and typed hole inside a generic body | Render the retained declaration binders and show rigid types without exposing internal inference identifiers. | Focused tool output cases. |
| Artifact-only consumers, inferred joint calls, and joint public-alias instances with primitive, record, nested ADT, and callback arguments | Agree on checked result and runtime representation; no cross-instance cast or linkage failure. | JVM lowering and execution boundary cases. |

The current source-surface specification owns accepted and rejected declaration
fixtures plus formatter round trips. Put inference, rigidity, scheme scope,
substitution, and recovery assertions in focused compiler tests. Add checked
examples under `examples/specification/` for observable compiler, diagnostics,
public-interface, and backend contracts. Each backend case must identify the
instantiation or representation failure it detects. Standard-library API
behavior remains in companion tests under `crates/veln-stdlib/veln/`, following
the [test placement policy](../reference/toolchain-test-harness.md#test-placement-policy).
This proposal does not require migrating standard-library APIs in the same
implementation change.

## Related work and alternatives

| Inspected primary source | Finding and applicability limits | Design consequence |
| --- | --- | --- |
| Simon Marlow, editor, [Haskell 2010 Language Report, sections 4.1 and 4.5](https://www.haskell.org/onlinereport/haskell2010/haskellch4.html) | Generalization quantifies variables not fixed by the environment; type classes express overloaded operations. Haskell's equality-based inference and evaluation model do not define Veln's refinement, subtyping, or effect rules. | Adapt independent instantiation and preserve environment-bound variables. Use explicit Veln binders initially; defer constraints and broad inference. |
| Haskell project, [A Gentle Introduction to Haskell, section 12.1](https://www.haskell.org/tutorial/pitfalls.html#sect12.1) | Ordinary received function parameters cannot be instantiated at two unrelated types within the receiver. | Keep callback parameters monomorphic; treat higher-rank callbacks as a separate extension. |
| OCaml manual, version 5.3, [Polymorphism and its limitations, sections 1.1–1.3](https://ocaml.org/manual/5.3/polymorphism.html) | Shared mutable storage and state hidden by a returned function distinguish weak unknowns from universal variables. The value restriction conservatively limits generalization; its relaxed form uses covariance. Veln needs its own safety argument for its effects and resources. | Preserve known schemes through transparent aliases, but defer generalization of evaluated initializers. Q2 excludes broader syntactic and effect-based eligibility from the first delivery. |

Direct-call-only generics would leave `let f = identity` unexpectedly weaker
than its target. Fixing `f` from its first use would make unrelated call order
change acceptance. The baseline rejects those alternatives in favor of
preserving the known scheme. Full Hindley–Milner inference would also generalize
new definitions and locals; that broader change is deferred because Veln's
current inference and explicit public interfaces have different boundaries.
The sources above support these design comparisons, not implementation
correctness or a claim of complete Haskell compatibility.

## First-delivery decisions

Q1–Q9 are resolved for this proposal's first delivery. Excluded extensions need
separate proposals; their absence is not an implementation gap in this scope.
The linked source-surface rules identify the completed declaration syntax; the
remaining decisions specify future semantic and toolchain behavior.

### Q1: Source surface and name resolution

The current
[function declaration binder syntax](../specification/source-surface.md#function-declaration-binders)
owns the accepted list forms, syntax-tree spans, declaration-form exclusions,
parser recovery, and canonical formatting. The
[diagnostic contract](../specification/diagnostics-json.md#diagnostic-families)
owns the corresponding observable diagnostic identifiers, ordering, and
primary spans. The existing expression grammar also retains the name-path and
balanced-angle suffix followed by `(` rule, so a qualified typed call remains
syntactically distinct from comparisons without consulting symbol types.

The current [type rules](../specification/types.md#usage-and-annotations) own
ordinary binder declaration identity, declaration-local scope, and visible-type
shadow rejection for public and private functions. Shadow lookup is scoped by
the declaration's owning package and module. They also require complete
signatures on binder-bearing declarations. Source-loaded direct calls without
an effect-row binder support explicit and inferred instantiation; joint
ordinary-type/effect-row declarations support complete explicit ordinary lists
with an inferred row. Both direct-call boundaries include visible cross-module
and dependency functions selected through imports and module import aliases.
Transparent joint local aliases retain both binder lists and accept complete
explicit ordinary calls. Public ordinary-type re-exports also retain schemes.
Remaining Q1 work is omitted-argument joint inference, joint public schemes,
and joint monotype selection.
Artifact-only cross-package consumption remains under Q7.

The current explicit declaration and transparent local alias rules fix every
ordinary parameter in declaration order and infer the declared effect row.
Remaining public alias work must apply that same rule through a joint scheme.
A monomorphic function value cannot receive type arguments. Standalone `identity<Int>`
function values and type application to arbitrary expressions remain unsupported;
an annotated ordinary scheme binding selects a monomorphic function value instead.

| Remaining typed-call boundary | Required observation |
| --- | --- |
| A joint ordinary-type/effect-row typed call through a public alias scheme | Check the complete explicit list against that scheme in declaration order. |
| Such an alias call with wrong explicit arity or incompatible arguments | Reject without changing any reusable scheme. |

### Q2: Scheme preservation without new generalization

The current [local alias rules](../specification/types.md#local-generic-function-scheme-aliases)
own transparent single-name, unannotated local scheme preservation, including
joint binder lists for complete explicit calls, parenthesis transparency,
monomorphic parameter/local aliases, and the ordinary-only boundary requiring
complete monotypes in evaluated expressions and aggregates.

The current public alias rules also preserve source-loaded ordinary schemes
through imports and re-exports. Remaining Q2 work extends public preservation
to joint ordinary-type/effect-row schemes and adds artifact-only consumers.
Preserve their known binder lists, not new quantifiers inferred from a factory,
field, branch, or container.
The [OCaml shared-state example](https://ocaml.org/manual/5.3/polymorphism.html#ss:valrestriction)
explains this conservative boundary. Neither syntactic-value generalization nor
an empty inferred effect set is adopted as a sufficient condition for new
quantifiers.

### Q3: Context and local completion

The current [inference rules](../specification/types.md#inferred-generic-direct-calls)
own immediate direct-call inference and pending monomorphic local completion for
source-loaded ordinary-type declarations without an effect-row binder. They also
own the result-occurrence restriction, retained-bound validation, rejected-state
preservation, and incomplete-binding diagnostic.

The current local and public alias rules apply these boundaries to source-loaded
ordinary-type schemes and their call results. Remaining Q3 work extends them to
joint ordinary-type/effect-row calls and aliases. Such an extension must preserve one local monotype rather than a first-use specialization
of a reusable scheme. Joint pending instances must retain both type and row
constraints until a valid completion. They must not escape checked functions or
repeat runtime initialization.

### Q4: Bounded type constraints

The current [inferred direct-call rules](../specification/types.md#inferred-generic-direct-calls)
own contextual projection, lower joins, upper meets, invariant equality,
function-input polarity, full argument-shape validation, and immediate
ambiguity, as well as retained-bound validation for ordinary-type pending
locals. Current [monotype selection](../specification/types.md#generic-declarations-as-monomorphic-function-values)
uses the same polarity and full-shape validation for declaration, local, and
public ordinary scheme references. Remaining joint type/row instances must use
those same bounded rules. A joint pending completion must validate all retained bounds
before publishing a substitution. No extension may introduce a
universal top, synthetic intersection, cross-ADT union, or arbitrary default to
complete an otherwise unresolved parameter.

### Q5: Type and effect substitution

The current [explicit joint-call rules](../specification/types.md#explicit-types-with-an-inferred-effect-row)
fix ordinary arguments and infer one row, recheck callbacks against the complete
substitution, and commit or discard the instance together for declarations
and transparent local schemes. Remaining Q5 work extends this to omitted
ordinary arguments, joint pending locals, public aliases, monotype selection,
and artifact-only consumers. Joint public aliases must retain both binder
lists. Expected callback monotypes must constrain ordinary types and effect
inclusion together; resolving one kind must not discard the other's facts.

Use the existing
[row solver contract](../specification/types.md#compatibility-and-limits):
choose the least row satisfying all lower bounds, check all upper bounds, and
retain rigid enclosing tails. A call-bound row without a lower bound becomes
empty, even when it occurs only in a result; an unresolved ordinary type does
not default to any type. Concrete declared effects and argument-evaluation
effects remain observable. An enclosing rigid row is never replaced by empty.

For `apply<T, U, effect E>(f: fn(T) -> U effects [...E], x: T) -> U effects [...E]`,
where the body is `f(x)`, the remaining omitted-argument call
`apply(callback, 42)` with a pure `fn(Int) -> String` callback must infer `T = Int`, `U = String`, and an empty call row. A callback with `stdio`
adds `stdio`; a callback using an enclosing rigid row retains that tail.
An incompatible `x` or an effect upper-bound conflict rejects the call and
publishes neither its tentative type result nor its row solution. This does
not suppress independent diagnostics or legitimate effects from evaluating
argument expressions. In Q3's pending-local case, keep the joint constraints
local until completion. Row-only declarations retain their current behavior.

### Q6: Shared JVM implementation

The current [execution rules](../specification/execution.md#explicit-generic-call-execution)
and [inferred-call boundary](../specification/execution.md#inferred-generic-call-execution)
own one erased Object-boundary body per source-loaded declaration, boxed
primitive and structural representations, retained checked instance types, and
ordered single argument evaluation. These rules also preserve rigid recursive
groups; erasure does not admit type-changing recursion.

Current [monotype function-value execution](../specification/execution.md#generic-monotype-function-value-execution)
also uses this boundary, as do
[local scheme aliases](../specification/execution.md#local-scheme-alias-execution)
and source-loaded [public scheme aliases](../specification/execution.md#public-scheme-alias-execution).
Remaining inferred joint calls, joint public schemes, joint monotype values,
and artifact-only consumers must select that owning shared body and
preserve compatible primitive, record, ADT, and callback representations. A transparent
alias cannot select a first-use specialization. Retain the accepted type and
row substitutions through checking and typed lowering; ordinary type and row
arguments add no runtime type parameters. Use the existing function-value call
boundary for callbacks. Schema reflection requiring a concrete runtime type
descriptor remains outside this proposal without a separately designed witness.
Defer monomorphization and hybrid specialization until a separate performance
case justifies them. Artifact-only linkage, inferred joint calls, joint public
scheme linkage, and joint monotype-value effect preservation still require
executable acceptance evidence.

### Q7: Artifacts, tooling, and diagnostics

The syntax tree and lowered AST already retain ordered type binders, the
optional row binder, and source spans. Semantic function declarations identify
each ordinary binder by owning declaration identity and ordinal. Printed names
are presentation, not identity. The remaining scheme representation must also
distinguish ordinary binders, effect-row binders, instantiations, and recovery
unknowns. Core and typed IR retain schemes on declarations and each accepted
call's substitution until the erasure boundary; JVM emission follows Q6.

Source-loaded explicit and inferred instances, completed ordinary-type
pending locals, complete monotype function-value selections, and ordinary-type
local and public scheme instances retain
substituted types and owning targets through semantic queries, checked core, and typed IR, including
dependency-owned binders and nominal types. This does not establish artifact
round-trip support. The remaining package/interface artifacts must retain
ordered binders, signature structure, effects, and referenced nominal declaration
identities. Re-exporting a function
retains its owning scheme identity. Round-trip loading and separate consumer
checking must preserve independent instantiation. Version any affected
artifact schema and reject an unsupported version explicitly instead of
silently loading a generic signature as monomorphic. Do not require stable
internal inference-variable numbers across runs.

Generated docs and declaration hover render `fn identity<T>(value: T) -> T`
and the combined binder spelling from Q1. Call hover shows its instantiated
signature. A typed hole checked as rigid `T` reports `T` in its binder scope;
candidate matching cannot offer `Int` as arbitrary `T`. A local of that same
rigid `T` is an eligible candidate. JSON identifies binder provenance without
using machine addresses or exposing transient solver identifiers as identities.

| Remaining diagnostic work | Primary diagnostic location | Related context to add |
| --- | --- | --- |
| Wrong explicit type arity through joint type/row public aliases | Type argument list | Declared binder list and required count. |
| Incompatible inferred joint or joint public-alias type/row substitution | Failed argument or explicit type argument | Relevant parameter/binder and conflicting bound. |
| Unresolved joint type/row pending local | Omitted local binding | Initializing call and unresolved binder. |

The current
[diagnostic contract](../specification/diagnostics-json.md#diagnostic-families)
owns explicit joint declaration and local-alias call count, substitution,
row-bound provenance, and unsupported joint local-use diagnostics, source-loaded
ordinary public-alias count, substitution, and monotype-selection diagnostics, immediate inferred ambiguity, ordinary-type pending-local diagnostics,
and bound conflicts, as well as the
implemented binder-shadow identifier, primary span, details, and related
visible declaration. It also owns the expected-then-actual binder
provenance for a call argument that crosses two declaration-owned rigid
parameters, including when a transparent alias selects the expected
declaration. Body-result and concrete-only body or executable-contract operand
mismatches also carry the compared rigid parameter's declaration provenance
under that contract. Choose identifiers for the remaining rows during
their implementation using the repository's existing registry. Human and JSON
cases must establish those failure facts and spans; human output must include
the related binder context. Fixing names or serialized field layouts without
their implementation would not establish that contract.

### Q8: Callable forms and executable contracts

The source parser restricts ordinary type binders to ordinary fixed-arity
functions and rejects generic `test`, variadic, and `callsite` declarations.
The current [type](../specification/types.md#usage-and-annotations) and
[contract](../specification/contracts.md#predicate-usage-and-validation)
specifications own rigid binder scope through function signatures, bodies, and
executable contracts. Existing nongeneric and row-only forms retain their
current rules.

The remaining scheme implementation must not expose a partially generic
signature. Calls in contracts instantiate independent helpers. A fixed-arity
generic function may accept a compatible monomorphic callback, subject to
existing callback compatibility. Generic static proof abstraction and
contract-bearing callable types remain separate proposals.

### Q9: Larger polymorphism

Exclude type classes/traits, inferred constrained signatures, higher-kinded
parameters, higher-rank callable types, and annotated polymorphic recursion.
The current
[function declaration binder syntax](../specification/source-surface.md#function-declaration-binders)
already rejects declaration-list bounds. The remaining work rejects nested
quantifiers in callback, field, or element types rather than erasing them.
A recursive cycle changing a declared rigid instance fails at the changing
call, even with explicit type arguments. This is an observable first-delivery
boundary.
Each extension needs its own proposal, safety argument, and acceptance model;
none blocks the unconstrained rank-one baseline.

## Readiness and lifecycle

The baseline is ready for implementation because Q1–Q9 resolve the design
choices and the implementation approach below identifies how they connect to
the existing compiler. Readiness requires a sufficiently clear way to implement
the selected behavior, not a separate prototype or passing implementation
tests. The acceptance tables specify what implementation must verify.
Excluded extensions do not block the baseline.

### Implementation approach

This is implementation guidance, not an additional observable language
contract. The existing mechanisms provide starting points; generic-function
support still needs the changes and acceptance coverage described here.

| Concern | Existing starting point | Planned change |
| --- | --- | --- |
| Typed generic calls | Source-loaded explicit calls, including joint declarations and local aliases with fixed ordinary arguments, and ordinary-only inferred calls, pending locals, and monotype selections independently substitute declaration-owned binders through checking and typed lowering across modules and packages. | Extend Q1 to omitted-argument joint calls, joint public aliases, and joint monotype selection without changing the source grammar. |
| Rigid definitions and independent instances | Semantic function signatures carry declaration-owned ordinary binders through complete annotations and rigid body checking; current private inference applies only to declarations without ordinary binders and rejects signature contributions containing another declaration's rigid parameter. | Preserve independent instantiation and rigid recursive-group checks for inferred joint calls, joint public aliases, and joint monotype selection under Q9. |
| Type and effect inference | Ordinary direct calls collect complete polarity-sensitive bounds and can retain one pending local monotype; explicit joint declaration and local-alias calls fix ordinary types and substitute one row. | Extend Q3–Q5 to omitted-argument joint inference and joint pending locals, publishing type and row solutions together. |
| Aliases and public interfaces | Name resolution identifies declarations and imports; source-loaded local schemes (including explicit joint calls), ordinary public schemes, and ordinary per-use monotype selection are implemented. | Extend public aliases and monotype selection to joint schemes, and retain binder identity in versioned interfaces under Q7. |
| JVM emission | Source-loaded explicit calls, including joint declaration and local-alias calls, and ordinary-only inferred calls, pending locals, and monotype values use one shared Object method per declaration. | Extend the shared-body boundary to inferred joint calls, joint public schemes, joint monotype values, and artifact-only cross-package instances under Q6. |

Q1 identifies the current declaration syntax. Q4 and Q5 identify the current
inference and effect rules being extended, and Q6 identifies the relevant
backend code. This provides an implementation route without introducing a
second parser, solver, or backend as a readiness gate.
Production integration may still reveal a design conflict. Revisit the affected
decision if implementing an acceptance case requires changing the selected
behavior or its scope; ordinary implementation work and missing tests do not
by themselves make the design unready.

### Production acceptance still required

| Planned case | Required observation | Verification destination |
| --- | --- | --- |
| Public alias chains with joint binders, with calls in both type orders | Preserve type and row schemes without first-use freezing. | Scheme tests and indirect JVM execution. |
| Joint-binder scheme alias in an `if`, record field, or factory-selected callable, with and without a complete monotype context | Accept only the supported monotype use; reject attempts to retain quantifiers. | Context and negative generalization tests. |
| Omitted-argument or joint public-alias `apply` with pure, `stdio`, and rigid enclosing-row callbacks; incompatible input or row upper bound | Produce the Q5 substitutions; publish neither tentative type nor row on failure. | Joint-solver tests and effect-boundary cases. |
| Generic signature exported, serialized, loaded, and re-exported | Preserve owner identity, arity, visibility, and independent use; reject an unsupported schema version. | Artifact round-trip and separate consumer tests. |
| Rigid-`T` hole with a local of `T` and an unrelated `Int` local | Render `T`; include the former candidate and exclude the latter. | Hover/hole JSON and human output cases. |

During implementation, move remaining supported behavior and checked acceptance
examples into the current type, effect, and affected tooling
specifications. Keep only incomplete scope here. Remove this proposal and its
catalog entry when no active scope remains. Current specifications and root
feature summaries must not advertise generic functions merely because this
proposal exists.
