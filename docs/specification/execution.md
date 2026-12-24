---
role: specification
authority: normative
specification-coverage: usage=#runtime-readiness-and-host-boundaries; behavior=#runtime-readiness-and-host-boundaries; limits=#cleanup-limits
update-when: The source-checking boundary for ordinary Int division or remainder, checked-core readiness, typed-IR readiness, module immutable-value execution, source-visible runtime or binary-schema codec behavior, HTTP/2 service ownership or cleanup on execution failure, JVM backend, or execution evidence contract changes.
---

# Execution Boundary

This page is the authority for execution readiness, runtime values, codecs,
host boundaries, and observable output. HTTP/2 protocol details belong to
[http2.md](http2.md).

## Explicit generic call execution

The [explicit generic direct-call facility](types.md#explicit-generic-direct-calls)
retains substituted parameter and result types in checked lowering. Every
instantiation calls one erased, shared JVM body for the declaration; concrete
type tuples do not generate additional methods. Ordinary type arguments add no
runtime parameters. The selected declaration's identity determines the target,
including for complete import paths and module import aliases that select a
visible source-loaded declaration in another module or dependency package.
Dependency instances link to the owning declaration's shared body; the consumer
does not recheck or specialize its body for a concrete type tuple.
A spelling shared with a compiler-known host call does not redirect an ordinary
generic instance to that host call. Primitive values cross the existing boxed Object method
boundary, and records, nested ADTs, and monomorphic callbacks retain their
ordinary runtime representations. A substituted `Float` result used directly
as an arithmetic operand retains `Float` typing through lowering and execution,
including when an unannotated local stores the operation's result.

Calls evaluate value arguments once, left to right, and preserve concrete
effects from both argument expressions and the generic body. Private wrappers
retain those effects at public call boundaries. A returned monomorphic callback
also retains its concrete invocation effects. Recursion uses
the same shared body and remains subject to the rigid recursive-group typing
rule; erasure does not permit type-changing recursion. The checked
[`generic-explicit-direct-calls`](../../examples/specification/run/generic-explicit-direct-calls/)
execution covers representation compatibility and observable evaluation order.
The [`boundary execution`](../../examples/specification/run/generic-explicit-boundaries/)
checks qualified declaration targeting and effectful callback representation.
The backend's
[`generic_explicit_direct_calls.rs`](../../crates/veln-backend-jvm/src/tests/generic_explicit_direct_calls.rs)
checks the generated method table and Object descriptors independently of
runtime output. The checked
[`cross-module execution`](../../examples/specification/run/generic-cross-module-explicit-calls/)
also covers import-selected linkage, namesake separation, structural values,
monomorphic callbacks, and ordered effectful arguments. The
[`source-dependency execution`](../../examples/specification/run/generic-cross-package-explicit-calls/)
checks the same boundary through dependency manifests, with same-spelled
consumer and dependency declarations and owner-specific nominal types. The
backend method-table test also loads those dependency sources and checks one
Object method per reachable owner. Schemes loaded only from compiled
package/interface artifacts, runtime type witnesses,
and monomorphization are not part of this facility.

Explicit ordinary arguments on a [joint type/row declaration](types.md#explicit-types-with-an-inferred-effect-row)
use the same shared body. The accepted ordinary types and solved callback rows
survive checked core and typed IR; neither ordinary types nor effect rows add
runtime arguments or call-site specializations. Different `Int`/`String`,
`Float`, structural, and callback instances use the declaration's one erased
method. An enclosing rigid row changes no runtime representation. Imported
source declarations, including dependency-owned targets selected through module
aliases, retain that owner at the erased boundary.

The checked [`joint execution`](../../examples/specification/run/generic-explicit-joint-calls/)
observes independent type orders, callback invocation and returned callback
effects, source-import linkage, and one left-to-right evaluation of an effectful
callback factory and value argument. Its source comments identify the type
substitution, result-row, and erased callback failures detected by those
observations. The method-table tests above check one shared Object descriptor
per declaration and no extra type or row parameters. Joint omitted-argument
inference and artifact-only linkage are not part of this boundary. Transparent
local and public joint aliases use the [local](#local-scheme-alias-execution)
and [public alias boundaries](#public-scheme-alias-execution).

## Inferred generic call execution

[Inferred direct calls](types.md#inferred-generic-direct-calls) retain
the accepted instance's parameter and result types through checked core and
typed IR. They use the same erased, shared declaration body and boxed Object
boundary as [explicit calls](#explicit-generic-call-execution); omitting type
arguments does not create specialized methods or runtime type arguments.
Imported source-dependency instances retain their owning target and nominal
type identities rather than selecting a caller-local namesake or host call.
Value arguments still evaluate once, left to right, with concrete argument and
declaration effects. Different primitive, record, ADT, and monomorphic callback
instances do not freeze each other or change runtime representation.
A result determined from structural arguments retains its
[numeric operand type](types.md#inferred-generic-direct-calls) through lowering
and execution, including negative values and block results and when the
operation's result has no written annotation. Destructured block locals and
complete branch results preserve the same operand type as explicit instances
and result annotations. Pipelines preserve their completed call result too;
the piped value evaluates before the target's remaining arguments, once each.
Private wrappers retain a transported callback's invocation effects
when they call it, including callbacks carried through nested generic calls
and ADT payloads; merely transporting that callback remains pure. A callback
selected by a branch, or returned by a monomorphic local factory inside a
block or branch, remains callable when returned through a private wrapper.
Calling the factory transports the callback; calling the returned callback
requires its concrete invocation effects.

A pending direct call in an unannotated local uses its completed monomorphic
parameter and result types at this same erased boundary. Later-statement
completion is static: the initializer still executes at its original statement,
once, before later uses. It does not replay argument or body effects. Aliases
refer to the same monomorphic result, not a scheme or a new invocation. Concrete
callback invocation effects remain on the returned value. The checked
[`pending-local execution example`](../../examples/specification/run/generic-pending-local-completion/)
observes ordered initializer effects, source-dependency nominal values, a
returned callback, and cross-module completion. The method-table tests below
also check that these completed instances share their owning Object methods.

A known parameter can also complete a monomorphic local for another argument
of the same call. For example, after `let xs = []`, a call to
`choose<T>(fixed: Vec<Int>, value: T) -> T` with `choose(xs, xs)` retains
`Vec<Int>` as its result type through checked lowering. A transparent alias of
`xs` can supply the second argument. An unannotated local storing that result
supplies the completed type to a later generic call. This applies to direct
calls and local scheme alias calls. Completion neither replays the initializer
nor removes the accepted callees' concrete invocation effects. The checked
[`same-call completion example`](../../examples/specification/run/generic-same-call-completion/)
declares the required public effect and observes the completing call's body and
the later call's body once each.

A later argument can also use that completed local inside a block initializer
or a match payload. These inner calls retain their accepted instance types and
concrete effects at the same shared Object boundary. Static completion does
not run the inner body during checking or add another runtime invocation. The
checked [`region-completion example`](../../examples/specification/run/generic-same-call-regions/)
declares the public effect and observes the inner body once for each block,
match, and match-arm block invocation, in source order.

The same execution boundary applies when explicit ordinary type arguments or
monomorphic parameters supply the completing context. Direct calls and local
function aliases preserve the inner instance's types and invocation effects,
even when the outer callee is pure and the inner call occurs in a non-tail
initializer. The checked
[`known-parameter execution example`](../../examples/specification/run/generic-known-call-regions/)
observes each wrapper's label followed by one inner body execution for explicit
direct and alias calls and monomorphic direct and alias calls. Ordinary generic
instances still share their owning declaration's erased body; monomorphic
function aliases retain their ordinary indirect-call boundary.

An operation's declared parameter context can select an ordinary generic
instance in a `perform` argument, including a call returned by a `begin` block.
The selected owner, callback type, and concrete parameter and result types
survive checked core and typed IR and use the same shared erased body.
Resolving the context does not execute the call during checking or repeat it
at runtime. Handling the operation's nominal effect does not discharge an
argument call's unrelated invocation effects. The checked
[`operation-context execution example`](../../examples/specification/run/generic-perform-context/)
handles `Consume`, declares the remaining `stdio` effect, and observes each
argument call's body once, in source order, for inferred alias, block, direct,
and explicit alias calls.

A handler's construction parameters can likewise select an ordinary generic
instance, independently of the handled body's result type. Selection preserves
the same concrete types and owner through checked core and typed IR and uses
the declaration's shared erased body. Construction arguments run once, left to
right, before entering that handler; the handled body runs afterward. An alias
initializer does not run the generic body. The
[`handler-context execution example`](../../examples/specification/run/generic-handler-context/)
observes alias creation, the selected call, the next construction argument, and
the handled body in that order. Its public entry declares `stdio`; handling
`Ask` does not discharge the construction call's unrelated invocation effects.

A call whose argument block completes an existing monomorphic local preserves
its concrete result type at the erased boundary. Independently completed list
fields likewise retain their selected instance types. Resolving these static
constraints does not execute argument effects; runtime evaluation remains once
per argument in source order. The
[`composite execution example`](../../examples/specification/run/generic-inferred-composite-completion/)
observes an `Int` block result, an independent `String` instance, and ordered
list-label effects followed by the generic declaration's effect. Nested calls
whose record arguments complete from independent `?`-propagated hints retain
the same runtime boundary. The
[`nested propagated-hint example`](../../examples/specification/run/generic-inferred-fallback/)
observes separate `Int` and `String` results and the leaf, inner hint, inner
body, outer hint, and outer body effects in that order, once each.
The [`provisional-bound execution`](../../examples/specification/run/generic-inferred-provisional-bounds/)
compares inferred, explicit, and annotated instances after singleton and
record-width joins. It observes the propagated base variant and the first and
second argument effects once each, in that order.

The checked [`direct-call execution`](../../examples/specification/run/generic-inferred-direct-calls/)
and [`source-dependency execution`](../../examples/specification/run/generic-cross-package-inferred-calls/)
observe independent instances, Float operand typing, nested structures,
callback invocation, and ordered effectful evaluation. The checked
[`reader-boundary execution`](../../examples/specification/run/generic-inferred-reader-boundaries/)
compares inferred, explicit, and annotated Float operands and observes a returned
callable, lexical factory results, private invocation effects, and pipeline
argument evaluation order. The backend
[`method-table tests`](../../crates/veln-backend-jvm/src/tests/generic_explicit_direct_calls.rs)
check shared Object descriptors independently of output. This boundary
also applies through [transparent local scheme aliases](#local-scheme-alias-execution).
It does not add joint ordinary-type/effect-row inference or artifact-only
generic consumers.

## Generic monotype function-value execution

A [generic declaration selected at a complete monotype](types.md#generic-declarations-as-monomorphic-function-values)
retains that instance's callable type and declaration owner through semantic
queries, checked core, and typed IR. Creating it constructs a function value;
it does not run the body. Invocation uses the existing function-value call
boundary and the declaration's one shared erased JVM body, without runtime
type arguments or specialized methods.

Primitive arguments and results retain their boxing/unboxing behavior at the
Object boundary. Records and ADTs retain their ordinary structural and nominal
representations. Concrete invocation effects are preserved, including when a
selected value is passed to a monomorphic callback parameter. An outer generic
function can transport its rigid parameter through a selected callback without
specializing either declaration body.

The checked [`JVM example`](../../examples/specification/run/generic-monotype-function-values/)
observes primitive and structural indirect calls and distinguishes value
creation from an effectful invocation. The backend
[`method-table test`](../../crates/veln-backend-jvm/src/tests/generic_explicit_direct_calls.rs)
checks one Object method per declaration and concrete function-value IR types.
The selected value is monomorphic; a transparent local binding can instead
retain a [function scheme](#local-scheme-alias-execution). Monotype selection
requires an ordinary-only scheme. A retained joint local scheme supports calls
with complete explicit ordinary arguments and an inferred effect row, not
monotype selection. Neither facility links artifact-only generic consumers.

## Local scheme alias execution

[Transparent local scheme aliases](types.md#local-generic-function-scheme-aliases)
retain their source-loaded declaration owner. Creating a direct or transitive
alias does not run the body or its invocation effects. Each supported call retains its own substituted parameter and result types through semantic
facts, checked core, and typed IR. It calls the owner's existing shared erased
Object-boundary body, not a first-use specialization or a copied body per use.
Ordinary type arguments add no runtime parameters. Imported owners remain
distinct from consumer declarations with the same spelling.

Primitive boxing/unboxing, record and ADT representation, and monomorphic
callback transport use the existing generic boundary. An ordinary-only use
selected at a complete monotype becomes an ordinary function value targeting
that same body.
Alias calls evaluate arguments once, left to right, and require the concrete
invocation effects. Completing a pending alias-call result later is static:
the original initializer still runs once at its original position.
A callback transported through an ordinary instance into a separate row-only
call keeps its concrete function type through checked core and typed IR,
including when the row-only call returns that callback. This does not combine
ordinary and effect-row binders in one declaration. The
[effect rules](effects.md#effect-labels) distinguish transporting that callback
from invoking it. The same preservation applies to callback-bearing records
returned by `if` or `match` arguments: both the branch result and the ordinary
transport instances retain their concrete record types through lowering. The
[`branch execution example`](../../examples/specification/run/generic-row-record-branches/)
invokes each selected record's callback once, with the required callback and
transport effects declared.

Lists containing callback-bearing records preserve their concrete element and
ordinary transport-instance types through semantic facts, checked core, and
typed IR, including lists returned by blocks, nested in branch-valued records,
or passed beside an incomplete local completed by another parameter. Partial
expected element types guide checking without replacing that concrete evidence.
The ordinary transport still uses its declaration's one shared erased body.
Static list and sibling completion neither runs that body during checking nor
replays it at runtime. The
[`list execution example`](../../examples/specification/run/generic-row-lists/)
observes one transport execution after each wrapper label, first for a block
argument and then for sibling completion, with both transport and row effects
declared. The row-only callee in that example does not invoke the callback;
requiring its declared row does not itself execute the callback.

An ordinary instance selected from a constructor-pattern scrutinee context or
a schema's declared encode-input context uses the same shared erased owner.
Returning the input from a block does not change its concrete types or effects.
This also holds when a constructor payload carries that input, or when a
monomorphic variadic consumer supplies the nested call's result context.
Evaluating the payload or variadic argument calls the selected owner once;
constructing an outer ADT or packing the variadic tail into a list does not
replay it. A monomorphic alias of the consumer retains this boundary.
The [`input-context execution example`](../../examples/specification/run/generic-input-context/)
observes inert alias construction followed by exactly one body execution per
selected call, with the required public effect declared.

A deferred alias call uses the binding visible at registration under the
[name-resolution capture rules](name-resolution.md#value-calls-and-shadowing).
Shadowing that name with an alias of a different declaration affects subsequent
body calls, not the registered call's owner. The deferred call's arguments and
body execute only during cleanup. The checked
[`deferred execution example`](../../examples/specification/run/generic-local-scheme-alias-defer-capture/)
observes calls to the replacement owner during the body, followed by calls to
the original owner during cleanup, for direct and transitive aliases.

The checked [`JVM example`](../../examples/specification/run/generic-local-scheme-aliases/)
observes independent primitive, record, ADT, and callback instances, imported
owner linkage, pure alias creation, and ordered single evaluation. The
[`backend test`](../../crates/veln-backend-jvm/src/tests/generic_explicit_direct_calls.rs)
checks one Object method per owner and independently completed result types.
A joint local alias requires complete explicit ordinary arguments and infers
only its row. Its accepted types and rows survive checked core and typed IR,
and use the same shared owner method without runtime type or row arguments.
A pure callback, a concrete-effect callback, and a callback with a rigid outer
row have the same representation boundary as a direct joint call. The checked
[`joint alias execution`](../../examples/specification/run/generic-joint-local-explicit-aliases/)
observes inert alias creation, independent type orders, imported source owners,
callback/structural representations, and ordered single argument evaluation.
The backend method-table test above verifies one shared Object method per
original owner and no alias-specific methods.
This facility does not execute artifact-only imports, introduce generalization
of evaluated initializers, infer omitted joint ordinary types, or select a
monotype function value from a joint scheme.

## Public scheme alias execution

[Public function scheme aliases](types.md#public-generic-function-scheme-aliases)
and re-export chains use the terminal declaration's existing shared JVM body.
Each checked instance retains its concrete parameter and result types in checked
core and typed IR. An alias adds neither a specialized method nor runtime type
parameters. For an ordinary-only scheme, a selected monomorphic function value
calls the same owning body through the existing indirect-call boundary.
Source-loaded dependency exports and module import aliases change lookup, not
linkage or representation.

An invalid explicit type argument inside a joint call remains a source error
when the nested callee is compiler-known. `run` must reject an unknown effect
in that annotation before executing the enclosing generic body; early effect
inference refusing the instance cannot make the same source executable.
The [`refused annotation example`](../../examples/specification/run/generic-joint-public-annotation-selection-refused/)
checks that no body output or JVM artifact is produced. Its
[`legal counterpart`](../../examples/specification/run/generic-joint-public-annotation-selection-accepted/)
uses a valid type argument and declares both independent evaluation and
invocation effects, then observes the shared body exactly once.

Creating an alias or selecting an ordinary-only function value does not execute
the body. Calls evaluate arguments once in source order and retain the original
invocation effects, including through inferred private wrappers. Completing a
pending ordinary-only call result does not replay the call. Primitive boxing,
records, ADTs, and monomorphic callbacks cross the same representation boundary
as direct instances. Reversing concrete type uses does not specialize the alias.

The checked [`JVM example`](../../examples/specification/run/generic-public-scheme-aliases/)
observes direct and selected-value linkage through a dependency package's public
alias chain, nominally distinct ADTs, and ordered argument/body effects. The
[`method-table test`](../../crates/veln-backend-jvm/src/tests/generic_explicit_direct_calls.rs)
checks one Object method per original declaration and no alias-specific body.
A joint public scheme also uses the original shared body. Its complete
ordinary arguments and inferred row survive checked core and typed IR,
including callback parameter and result effects. When an accepted instance
[determines an omitted private result](types.md#inference-rules), the wrapper
signature and its caller's unannotated local retain that concrete result type
in checked core and typed IR. A valid nominal callback annotation does not
require a wrapper result annotation or a caller expected type for this
preservation. The
[`private-result lowering tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/nominal_private_results.rs)
check those type facts for local, imported, and source-dependency aliases.
A non-tail expression statement
discards the returned value, not execution of the call: arguments and the owning
body still run once in source order, with their required effects. Discarding an
`Int` or `String` result in a function returning `()` does not constrain that
instance to return `()` or fix the scheme for later calls. The checked
[`joint public JVM example`](../../examples/specification/run/generic-joint-public-explicit-aliases/)
observes independent type/row instances through dependency exports, nominal
ADT and callback transport, inert creation, and ordered single argument
evaluation. Dependency-owned ADTs retain their nested arguments across the
shared body, such as `Item<Vec<Int>>` and `Item<Option<Vec<Int>>>`; matching
the returned payload observes the same container values. The example checks
both shapes through re-exports and a transparent local alias. The same boundary
preserves callback and record payloads such as `Item<fn(Int, Int) -> Int>` and
`Item<{a: Int, b: Int}>`. Their internal commas do not introduce additional
arguments to `Item`. The example calls the returned binary callback and reads
both returned record fields. It also observes
an effectful discarded call through a transparent local alias and accepts
discarded results through direct declarations and
dependency re-exports. The method-table test also checks that joint aliases add
no body or runtime type/row arguments. The
[`admission-recovery JVM example`](../../examples/specification/run/generic-joint-public-admission-recovery/)
also executes the owning body for module-data and literal-pattern match
arguments, with results discarded through private wrappers. The corresponding
[`check example`](../../examples/specification/check/generic-joint-public-admission-recovery-json/)
requires their inferred invocation effects at the public boundary.
The [`context-admission JVM example`](../../examples/specification/run/generic-joint-public-admission-contexts/)
also checks same-type Float arithmetic, refined and inline `Result` propagation,
and legal deferred calls through the same shared body. Argument and body markers
detect replay or omission independently of the returned values.
An explicit `Float` instance used as a `Float` operator operand calls the same
owning body with its checked parameter and result representation.
The [`numeric-operand JVM example`](../../examples/specification/run/generic-joint-public-numeric-operand-calls/)
observes single, left-to-right evaluation through public and transparent local
aliases for arithmetic, comparison, and unary negation.
A monomorphic higher-order callback produced by an ordinary generic function
can cross the same joint-call boundary. Its nested parameter and result
effects retain their static variance without adding runtime type arguments.
A legal qualified generic annotation inside the argument block neither omits
nor replays the owning body. The
[`nested-callable annotation example`](../../examples/specification/run/generic-joint-public-nested-callable-annotations/)
executes these accepted forms through the shared JVM body.
Mutually compatible recursive callback bounds also retain the original body
linkage. The [`stable shared-row example`](../../examples/specification/run/generic-joint-public-stable-shared-rows/)
executes ordinary higher-order factories and their accepted joint consumers
through direct, public, and transparent local calls in reverse declaration order.
Transporting those callback values does not invoke their bodies.
This boundary requires declaration sources;
artifact-only linkage, omitted-argument joint inference, and joint monotype
function-value selection remain unsupported.

## Runtime readiness and host boundaries

Typed IR requires a complete checked-Core snapshot. Readiness must be
`Complete`, and every retained type position must be free of unresolved
`Unknown` types, including nested container, record and callable types. The
check covers declarations, module initializers, local bindings, deferred
captures, expression children, hidden call-site values and handler context
arguments, not only reachable call results. A blocked snapshot cannot enter IR
lowering even if its blocker list is empty. The immutable completion witness
borrows that snapshot; it cannot certify a subsequently mutated program.

Legitimate empty-value erasure remains
distinct from an unresolved type. Bound declaration parameters also remain
valid; completion does not require every generic declaration to be specialized.
If otherwise ready Core contains an unresolved type, the compiler reports
`core.type_incomplete` at the retained source span and emits no typed IR. The
explanation remains a related note. Core completion tests and the checked
pipeline regression inject unresolved types independently of the checker;
compile-fail examples ensure raw or mutable Core cannot bypass the IR boundary.

Reachable execution retains parameter types inferred from the complete
application before pruning unreachable bodies. Pruning does not discard the
constraints that completed a retained private function. Every retained body,
including a selected standard-library body, supplies its checked type facts
before Core construction. The
[`reachability regressions`](../../crates/veln-analysis/src/tests/reachability.rs)
check private companion calls and reachable standard bodies without restoring
unreachable application bodies to the executable program.

Building the JVM backend requires `javac` major version 25 or newer. The build
checks the selected compiler version before runtime compilation, reports both
required major 25 and the detected older major, and compiles the bundled
runtime with `javac --release 25`. The backend emits generated classes with
classfile major version 69. Consequently, executing generated code requires
Java 25 or newer; the `run` and `test` command specifications define the owned
pre-launch rejection for an older selected runtime. The toolchain provides no
older-JDK or lower-classfile fallback.
The build selects a usable `javac` from `PATH` and retains that selected path
for both the version probe and runtime compilation. A relative `PATH` entry is
resolved against the build working directory before either invocation. A
failed version-probe process stops the build even if its output contains a
recognized compiler banner; the build does not retry compilation with another
`javac` from `PATH`.
The build accepts a compiler major only from a `javac VERSION` banner. The
execution commands accept a runtime major only from a `java version "VERSION"`
or `openjdk version "VERSION"` banner. Unrelated wrapper output does not supply
the selected Java major. Missing, malformed, or conflicting recognized version
banners stop the build or command before runtime compilation or entry launch.
The accepted version starts with decimal release components, such as `25` or
`25.0.1`. It also accepts the legacy `1.8.0_472` form and an alphanumeric
prerelease after `-`, such as `25-ea`, with an optional numeric `+` build.
Modern release components are decimal and dot-separated. An underscore is
accepted only before the update component in the legacy `1.x` spelling.
Compiler banners must end after the version except for outer whitespace.
Text in a release component, a modern underscore component such as `25_0`, or
any compiler-banner suffix is malformed. Runtime banners can retain text after
the closing version quote, as produced by Java launchers.

Generated classes remain subject to JVM verification. For example, the
backend emits stack-map frames that pass Java 25 full verification for methods
whose unreachable control flow converges after paths carry different local
verification types. The [JVM classfile limits](#jvm-classfile-limits) section
identifies the representation checks that can fail before Java starts.

Explicit import aliases affect source lookup only. Lowering and reachability
use the selected target module and declaration identity for calls,
constructors, schemas, effects, and handlers. An invalid, recovered, reserved,
or colliding alias cannot itself make a module executable or add declarations
to the reachable set. Within one importing owner package and source module,
imports that resolve to one target module in one package origin are duplicate
targets and add no reachable declarations, even when a standard module is
written once as a relative path and once with its canonical `std::` path.
Equal target spellings in different importing owner packages remain
independent. A valid exact written path remains usable when only its local
qualifier collides. An alias-qualified call and a call through the full written
import path execute the same declaration. Same-named declarations with
distinct package or module identities retain separate runtime identities, and
an explicitly aliased import does not add a bare runtime call candidate. An
import-selected function or handler keeps its selected package identity
through reachability, lowering, and JVM linkage; a loaded namesake from another
package cannot replace the selected declaration. An imported handler retains
the declaration module as the lookup scope for private functions called by its
operation clauses. The checked
[`explicit-import-alias-runtime`](../../examples/specification/run/explicit-import-alias-runtime/)
and
[`explicit-import-alias-handler`](../../examples/specification/run/explicit-import-alias-handler/)
cases exercise call and handler behavior through the JVM backend. The
[`explicit-import-alias-handler-identity`](../../examples/specification/run/explicit-import-alias-handler-identity/)
case checks that same-named handlers keep distinct declaration identities.
A run entry also retains its declaring-module identity when its reachable set
contains an imported function with the same name. The selected entry, rather
than the same-named imported declaration, is the JVM launch target. The checked
[`explicit-import-alias-entry-target`](../../examples/specification/run/explicit-import-alias-entry-target/)
case exercises that boundary.
A local application module whose written path starts with `std::` keeps
application runtime identity. Its full written path and an explicit alias can
execute the local declaration, while the standard-relative leaf alone remains
unresolved. The checked
[`explicit-import-alias-local-std-runtime`](../../examples/specification/run/explicit-import-alias-local-std-runtime/)
and
[`explicit-import-alias-local-std-origin`](../../examples/specification/run/explicit-import-alias-local-std-origin/)
cases cover the successful JVM linkage and the rejected relative lookup.
Import selection and quarantine also retain the package that owns the importing
source. Application and standard-library sources with the same module spelling
therefore keep independent import bindings through reachable lowering. The
checked
[`explicit-import-alias-owner-package-scope`](../../examples/specification/run/explicit-import-alias-owner-package-scope/)
case executes a standard import while a loaded same-spelled application source
owns a separate import.

The JVM host boundary associates resources created by `net::system()` with the
active `net::IO` handler frame. Popping that frame closes its remaining
listeners and streams before restoring the outer handler. The cleanup runs for
normal completion, propagated errors, and runtime exceptions. A copied handler
stack inherited by a child task refers to the same owner, so concurrent
operations observe the same close and ownership state. The frame becomes
closed to resource publication before cleanup starts. A child operation that
finishes creating a listener or stream after that transition cleans the new
resource according to its reported commit state and returns `InvalidResource`
instead of publishing it through the closed frame.
The frame closes retained resources in reverse publication order. A stream
accepted from a retained listener is therefore closed before that listener.
For the JVM lifecycle workload of distinct retained streams whose close
operations succeed, resource-release lookup work scales linearly with the
number of retained streams. The deterministic lifecycle harness counts
resource-identity equality checks instead of elapsed time. It compares 4,000
and 8,000 retained streams, permits at most four checks per stream, and requires
the larger workload to use no more than three times the smaller workload's
checks.
The [standard-library networking specification](standard-library-networking.md#network-operation-boundary)
owns the resolver controls, connection commit point, exact write-progress,
concurrent-operation, and resource state transitions for this handler. Task
cancellation stops the waiting system-handler call before join reports
cancellation. A platform resolver that ignores interruption can remain active
within the handler's finite resolver capacity.

The JVM runtime also provides the private adapters for the bounded
`io_provider` prototype. Within an active provider scope, the adapters can
publish read-only and mutable filesystem namespace tokens that retain the
required captured handler frames, owner, and private slot. Scope exit prevents
inherited child frames from allocating another token with that owner or reading
an existing token's private slot; the pure mutable-to-read-only projection does
not require an active owner. The adapters can also register `ReadFile`,
`WriteFile`, `UpdateFile`, `AppendFile`, and `Duplex` resources against their
required active operation handler frames. They retain the provider owner and
private slot in each resource and its projected capabilities. Standard `fs`
facade calls invoke the retained frame with the restricted token or capability,
even while another handler for the same nominal effect is active. Sequential
and positional byte IO calls do the same with two request exceptions. A
negative `io::read` or `io::read_at` maximum fails before provider dispatch. An
empty sequential `io::read` or `io::write` call validates the retained
capability and provider-owner state, then returns its empty success without
invoking the retained frame.
One frame can serve registrations for multiple owners; captured calls supply
and restore the operand's owner for matching slot access and byte-resource
registration. That invocation owner does not authorize namespace-token
registration: only the nearest lexical provider scope can register a
filesystem token. Owner exit disables ordinary resource projection, dispatch,
slot access, and publication before it invokes captured close handlers. Facade
and lexical dispatch both return the operation's `InvalidResource` shape
without invoking their provider. A close handler receives temporary slot
access only for the matching owner and exact resource being released, including
capabilities projected from that resource. Stale same-slot aliases and foreign
owners receive `InvalidResource`. Ordinary dispatch, including recursive close,
remains unavailable. Rejected access leaves unrelated provider state unchanged.
This boundary runs for normal return, a returned `Err`, an abrupt contract or
modeled runtime failure, and task cancellation. When restricted cleanup
succeeds during an abrupt failure, the original failure remains primary and
execution does not continue after the handled scope.

The four direct byte-transfer facades validate sequential and positional
provider replies against the submitted request without retrying an invalid
reply. The same private adapter implements `io::read_exact`, `io::write_all`,
and bounded `io::copy` by dispatching through the retained capabilities.
`read_exact` accumulates short reads, while `write_all` and `copy` retry only
the uncommitted write suffix. The helpers stop on provider failure, no
progress, or invalid provider counts and preserve their independently confirmed
bytes or progress. The
[standard-library filesystem and byte IO specification](standard-library-filesystem-io.md#provider-bound-dispatch)
owns the source-visible outcomes, validation rules, and remaining limits.
The JVM adapter also gives `fs::system_handler()` a bounded rooted-host path.
Within an active provider scope it captures an absolute directory. It can open
an existing regular child read-only and publish sequential reader, positional
reader, seeker, and closer capabilities backed by one host file channel. It can
also open an existing non-truncated writable child and publish the corresponding
writer capabilities. Sequential reads return their actual prefix or clean EOF;
native positional reads preserve the channel position, including for crossing-EOF
short data and subsequent sequential reads. Neither read path changes file bytes
or length. A missing read target returns `NotFound`, and a directory returns
`IsDirectory`, without creating a resource. A beyond-end seek followed by a
successful write extends the writable file without normalizing or asserting the
intervening gap bytes. Negative and overflowing targets fail before the channel position changes, which preserves the known
cursor and file state. Positional writes use an absolute byte offset and
preserve the native sequential position on success; they can replace bytes or
extend the file through the actual reported prefix without imposing a gap-byte
value. Negative offsets and already-closed channels return known-zero typed
failures before transfer. An attempted positional transfer that throws an IO
exception returns unknown progress. Attempted reads preserve only their
established buffer prefix and report unknown consumption. After uncertain
sequential consumption, nonempty sequential reads and relative seeks reject the
unknown cursor; a successful absolute `Start` seek can restore it only while
the channel remains open. Positional reads neither move nor restore that cursor.
Host interruption can close the channel and invalidate every view of that open.
The writable truncater can shrink the shared file and clamp only that open's
known cursor; targets at or above the current size preserve bytes and position.
An exception after a truncate attempt reports unknown commit and disables
nonempty sequential writes and relative seeks until an absolute `Start` seek
succeeds on the still-open channel. Prevalidated input failures preserve state;
closed channels are never reopened. The
[filesystem truncation contract](standard-library-filesystem-io.md#provider-bound-dispatch)
owns the bounded outcomes and recovery rules.
Other open modes, sync, metadata, namespace mutation, general host
translation, concurrent admission, and arbitrary uncertain-seek recovery remain
outside this execution path. Rooted namespace publication is serialized with
provider-owner closure and occupied-slot selection. Host-backed read- and
write-resource publication also rejects a closed owner and selects an
unoccupied slot, so neither path replaces a concurrent provider registration. If the owner closes after the
host channel opens but before publication, the adapter leaves the registry
unchanged and closes that exact channel once. The
[filesystem and byte IO specification](standard-library-filesystem-io.md#provider-bound-dispatch)
owns its source-visible contract and evidence.
A facade or accepted lexical provider open admitted before owner closure can
finish afterward. If its provider returns a registration candidate, that
resource is rejected instead of published and released once through the
captured close handler. A failed close outcome or a modeled Veln runtime
failure is retained. A fatal JVM `Error` from a close handler is not converted
into a retained release result. For registered-resource cleanup, the
runtime restores the current release authority, removes the current resource,
restores the handler stack, and then lets the same error escape. The publication
decision is atomic with owner closure and slot occupancy. One owner's active
release does not suppress another owner's independently admitted late-resource
release. Release code runs after registry
admission is relinquished, so a close handler can wait for an inherited child's
rejected registration without deadlocking. The deterministic
[`IoProviderOwnerLifecycleHarness`](../../crates/veln-backend-jvm/test-support/IoProviderOwnerLifecycleHarness.java)
gates publication across closure without host timing or filesystem state. It
also checks registered release after normal and abrupt runtime exits and a
fatal JVM `Error` from release, including throwable identity,
non-continuation, resource removal, and release-authority and handler-stack
restoration.
Low-level lexical dispatch does not acquire the broader captured invocation
authority. An accepted lexical provider open receives only its matching
per-call publication admission identity. After owner closure, a facade or
lexical byte operation nested in that open does not inherit its publication
admission. Registration attempted by the byte handler returns
`InvalidResource` and does not enter late-resource release. Lexical dispatch
rejects an operand from a different or closed provider owner before invoking
the selected frame, including when owners share that frame. If cancellation is
first delivered by a checkpoint in a close handler, the owner still attempts
all already-selected release handlers. The cancellation then resumes as the
primary unwind, so execution after the handled owner scope does not continue
and unrelated provider state remains unchanged. Cancellation combined with a
later ordinary cleanup failure and the F5 retry, release-order, and
cleanup-failure projection matrix remain unimplemented. This bounded lifecycle
is not a production filesystem. The
[standard-library filesystem and byte IO specification](standard-library-filesystem-io.md#runtime-prototypes)
owns the source-visible registration, projection, dispatch, failure, and
runtime-limit contract.

The same private adapter boundary implements opaque `io_provider::State<T>`
cells. Task-boundary freezing preserves a cell's identity. Updates serialize
admission and reject same-thread reentrancy on the same cell. Releasing an
admitted update signals at most one queued successor. Cancelling a queued
successor removes it before its callback runs and leaves later eligible
successors able to enter. A callback result publishes its replacement before a
pending cancellation is reported. A cancellation observed before admission or
at a generated callback checkpoint, and a callback or runtime failure before
publication, preserve the old value. Every completed, failed, or
cancellation-observing update releases the cell and any eligible successor.
Generated checkpoints remain active inside an admitted callback, including a
compiled tail-recursive callback; a pure callback that reaches no checkpoint
and does not return or fail retains the cell without a bounded cancellation
latency. Freezing state, context, replacement, and result values at this
boundary does not consume JVM call-stack depth in proportion to nested Veln
list depth. Deeply nested lists therefore do not strand an otherwise reusable
cell at the host boundary.

The JVM runtime also provides the bounded metric-series index reached by the
embedded standard package through private `production_metric_index_*`
compiler adapters. Application source cannot resolve those adapters as bare
prelude names or public standard-package declarations. The
[standard-library observability specification](standard-library-observability.md#production-metric-cardinality)
owns the source-visible series identity, admission, health, cancellation, and
state-bound behavior.

The JVM runtime provides the JSON record encoder and configured destination
writer reached by the synchronous and buffered JSON Lines handlers and their
direct exporter APIs. It also provides the identity generator used by
synchronous and buffered span export. During buffered shutdown, a pending
destination call that loses the interruption race returns without entering the
destination. A call that entered the destination can complete after
interruption without changing the frozen exporter state. Without a scoped
`host_effects::ObservationExporter` handler, the
writer flushes standard-error records or creates and appends UTF-8 bytes to the
configured file, and the identity generator adds a host-generated UUID to the
configured prefix and identity kind. A scoped Veln handler can replace writes
and identities for deterministic tests. The standard-library observability
specification owns the source-visible contracts for
[synchronous JSON Lines export](standard-library-observability.md#synchronous-json-lines-export)
and
[buffered export](standard-library-observability.md#buffered-json-lines-export).

If network-handler cleanup cannot confirm that every retained resource is
closed, leaving the handled scope produces a cleanup failure after attempting
the owner's other resources. That failure becomes primary after a successful
body. An `Err` selected for propagation by postfix `?` is still an ordinary
return value at this boundary. If handler cleanup fails while that return is
unwinding, the cleanup failure replaces the pending `Err`, and enclosing
deferred blocks and handler frames continue to unwind. If a contract failure,
runtime failure, or cancellation is already primary, it remains primary and
the network-handler cleanup failure is attached as a related cleanup failure
while unwinding continues.

Semantic diagnostics must be error-free before the compiler produces checked
core and typed IR. Command
analysis checks readiness for the selected entry before applying
command-specific execution or write policy. Holes, missing expressions,
constructor or call arity failures, and recognized concurrency blockers
prevent execution.

Checked core and typed IR store the validated binary64 value of each accepted
dotted-decimal, decimal-exponent, or hexadecimal-exponent Float literal. JVM
expression and pattern emission load that value directly; they do not parse
source text or substitute zero after a conversion failure. Contract emission
uses the same validated conversion boundary. Consequently, ordinary
expressions, patterns, and contracts agree at rounding, subnormal, and signed-
zero boundaries. The
[`Float literal conversion`](../../examples/specification/run/float-literal-conversion/)
evidence covers that agreement together with exponent notation, integer and
addition token boundaries, finite-subnormal values, and positive- and
negative-zero execution.

Ordinary numeric operators preserve the selected `Int` or `Float` mode through
checked core, typed IR, and JVM execution. They do not convert operands: `7 / 2`
evaluates to `3`, and `-(-7.0) / 2.0` evaluates to `3.5`. The
[`lexical numeric-mode example`](../../examples/specification/run/lexical-numeric-mode/)
checks both modes. When a computation starts with values of different numeric
types, use the [standard-library conversions](standard-library-numeric-constants.md)
to choose where rounding or checked truncation takes place. On the JVM, these
calls need no effect handler, and a failed conversion to `Int` returns `None`
rather than raising a runtime error.

Ordinary `Int` division and remainder with a
[constant-zero divisor](types.md#constant-integer-divisors) fail source
checking before execution. [Run JSON](run-json.md#static-diagnostic-gate)
describes the launch gate and its checked evidence.

If an executable `Int` division receives zero at runtime, the operation
fails. For example, the divisor can read a binding containing zero.
Earlier output remains observable,
registered `defer` computations run once as their scopes unwind, and later
statements on the failing path do not execute. When division by zero is the
uncaught primary failure, the JVM entry boundary resolves its source location
from the generated metadata after unwinding. It reports
`runtime.division_by_zero` at the divisor and identifies the failing operation
in a related note, even when several operations appear on the same source line
or JVM throwable stack traces are disabled. See
[JVM classfile limits](#jvm-classfile-limits) for the requirements when
running the generated artifacts directly.

Division operators written directly in [contract predicates](contracts.md#runtime-obligations)
or [schema predicates](#schema-execution) use their respective evaluation
boundaries, not this located failure. The located failure does not apply to
`Float` division or to `satisfy` constraints. The
[run command](command-run.md#human-output-and-errors) and
[run JSON](run-json.md#runtime-failures) specify how the failure is reported.
[Test JSON](test-json.md#cases) specifies the separate test runner record and
when captured stderr contains the diagnostic. If the operation fails in a
child task, the
[`task::join` contract](effects.md#concurrency-calls) governs what the caller
observes when it joins that task.

Scalar `Float` comparisons at execution follow the
[operator contract](types.md#operators-and-diagnostics), including its
non-finite and signed-zero boundaries. The checked
[`scalar-float-nonfinite-comparisons`](../../examples/specification/run/scalar-float-nonfinite-comparisons/)
case exercises that source-visible contract through the JVM backend.

Typed-IR lowering replaces each successfully evaluated closed `Int` or `Bool`
operator subtree in a function or test body with one scalar constant before
JVM emission. An executable function method whose result is entirely closed
loads that constant without calling runtime operator helpers. Module immutable
value initializer methods retain their operator execution. A dynamic parent
remains executable and evaluates its operands once from left to right; folding
does not short-circuit Boolean operands, remove calls, or change cleanup and
failure ordering. Folded integer results follow the
[executable integer rules](types.md#executable-integer-evaluation). The backend
materializes them directly across the full signed 64-bit range rather than
admitting them again as source literals. Focused IR and emitted-method evidence is in
[`expression_variants.rs`](../../crates/veln-ir/src/lowering/expression_variants.rs)
and
[`constant_folding.rs`](../../crates/veln-backend-jvm/src/tests/constant_folding.rs).

If an invalid computed shift count prevents folding, the residual operation
executes after any earlier output and unwinds registered cleanup on failure.
[Run JSON](run-json.md#runtime-failures) retains the original count and
operation spans. The checked
`examples/specification/run/literal-constant-folding-shift-failure-json/case.toml`
covers this projection. The JVM also keeps the located failure and cleanup
when a zero divisor is already immediate in residual typed IR; source
admission does not replace this backend behavior. JVM regressions check this
path separately from source admission for both division and remainder:
`crates/veln-backend-jvm/src/tests/residual_division.rs` and
`crates/veln-backend-jvm/src/tests/constant_folding.rs`, respectively.

An accepted module immutable value declaration reaches checked core and typed
IR. Both representations retain its package, module, and name identity, its
written annotation and checked type, visibility, declaration span, and finite
initializer tree. A selected same-module or imported reference is a distinct
module-value reference whose package-aware declaration identity survives
core-to-IR lowering. Source order, import order, import spelling, and equal
initializer data do not replace that identity. Focused structural evidence is
in the semantic
[`module_values`](../../crates/veln-sema/src/tests/module_values.rs) and
[`import_package_identity`](../../crates/veln-sema/src/tests/import_package_identity.rs)
tests and the typed-IR
[`successful_lowering`](../../crates/veln-ir/src/lowering/successful_lowering.rs)
tests.

Functions can read accepted module immutable values. The JVM backend
materializes strings, integers including the complete signed 64-bit domain,
binary64 values including finite values, infinities, and NaN, booleans, unit, records,
nullary and payload ADT constructors, including `Option`, `Result`, and `List`,
and references without invoking user code. A materialized string can contain a
null scalar or a supplementary Unicode scalar; the generated classfile uses
JVM modified UTF-8 for that value. Each reference selects the complete package,
module, and declaration identity, so same-module forward references, imported
or aliased references, and same-spelled declarations from distinct packages
produce their selected data independent of source, import, or first-use order.
Distinct identities also remain distinct when their source names normalize to
the same generated JVM identifier.
The embedded standard-library build may attach a trusted scalar marker to an
exact private bridge declaration under the reserved `std` identity. Semantic
lowering recognizes only the declared package, module, name, visibility, and
marker combination and materializes its compiler-owned scalar. Ordinary source
with the same text has no marker and follows ordinary literal semantics.
A valid acyclic
dependency chain remains executable when its declaration depth exceeds the
available JVM call-stack depth. A declaration set can span more materialized
fields and initializers than one JVM class constant pool can represent. The
backend partitions declarations into storage classes while retaining
declaration identity and dependency order. One initializer's construction
constants and helpers can span bounded generated classes. Several initializers
that share declaration storage do not accumulate their construction constants
in that storage class. Generated construction pieces are bounded by method and
class-wide constant-pool resources, and their dispatch is grouped so no owner
method must directly reference every piece. One admitted string does not need
to fit one JVM constant-pool string, and one admitted initializer tree does not
need to fit one JVM method or class constant pool. Materialization preserves
the complete string and every constructor node across the bounded generated
pieces. Reading the final value does not recursively evaluate the preceding
initializers. The
checked
[`module-value-runtime-execution`](../../examples/specification/run/module-value-runtime-execution/)
case exercises the supported values and identity boundaries. It also matches a
qualified module immutable value, reads the selected declaration through a
second qualified spelling under the arm-local refinement, and prints the
refined branch result. The focused
[`JVM backend test`](../../crates/veln-backend-jvm/src/tests/basic_backend.rs)
executes 20,000-node and 32,768-node constructor values and a
4,000-declaration chain with constrained compiler and JVM stacks. It checks
every constructor marker, terminal data, and final declaration value. The same
backend suite executes one record with 32,768 distinct extra field names,
several medium record initializers sharing declaration storage, and 11,000
distinct integer declarations spanning storage classes. Its deterministic
identifier-allocation workload compares 2,048 and 4,096 package identities
that normalize to one JVM name. It requires unique generated names, at most two
candidate checks per declaration plus the function count, and no more than
three times the work when the declaration count doubles. The run and test
command regressions execute a 65,536-byte module string and check its
independent length and boundary markers.

Module values do not add an effectful startup phase, user-code initializer
execution, mutable storage, or lazy runtime failure. Physical sharing between
reads is unspecified. Unsupported initializers, type and visibility failures,
unresolved dependencies, and initializer cycles remain semantic errors and
produce no executable typed program.

A named-type visibility failure in a public module value annotation is also a
checked-core and typed-IR blocker. The same applies to a variant-refinement
visibility failure in a public module value annotation, public function
parameter or result, or public variant payload of a public source ADT. This
applies when the written base
names the terminal ADT directly or resolves to it through a finite transparent
type-alias chain. The
failed function publishes no callable signature, and the failed ADT publishes
no imported public type fact. The same blockers close over ordinary named ADT
dependencies in public payloads, including transparent aliases and recursive
dependency cycles. A public function is also blocked when a parameter or
result contains an ADT in that closure. These ordinary references do not
produce a second privacy diagnostic. A direct or chained function alias cannot
restore execution readiness for an unpublished function. The
[type-checking contract](types.md#compatibility-and-limits) defines the
affected annotation positions and the valid private-function controls.

A refinement union whose successfully instantiated alternatives have different
resolved ADT identities or canonical generic arguments is also a checked-core
and typed-IR blocker. The invalid annotation quarantines the complete
containing function, effect operation, handler, or ADT-constructor signature,
so lowering cannot recover execution readiness from a valid sibling type. The
type-checking contract defines the comparison and quarantine boundary, and the
[diagnostic contract](diagnostics-json.md#diagnostic-families) defines the
focused failure and independently retained diagnostics.

A named-generic argument or function input, variadic-element, result, or
effect-set comparison whose nested variance path is incompatible blocks the
whole checked program. `veln run` reports the
applicable mismatch before entry selection and does not start backend or user
execution, even when the rejected declaration is not reachable from the
selected entry. The
[`generic-function-variance-command-rejected-json`](../../examples/specification/run/generic-function-variance-command-rejected-json/)
case checks the diagnostic result, absent JVM cache, absent Java invocation,
and absent user-output sentinel.

Direct and indirect calls to call-site-aware functions enter checked core with
a hidden `SourceLocation` argument. Calls from ordinary functions construct
that value from the call expression's complete resolved or generated span,
while call-site-aware wrappers forward their existing value. A generated span
resolves to its original path and coordinates only when both boundaries map;
otherwise, execution keeps the complete generated span. Runtime-backed callback
consumers bind the caller's context to a call-site-aware callback, including a
callback that runs in an asynchronous task. A runtime contract on a
call-site-aware function forwards its existing value when it directly calls
another call-site-aware function.
Library-generated spans use a canonical virtual path derived from the
package-relative source path and generator identity. The exposed path is
unchanged when the source tree moves between absolute roots. A captured
`SourceLocation` is an ordinary value: returning or storing it preserves the
same location for later observation after the originating function returns.
Call-site-aware run entries and the same contract call from an ordinary
function are execution gates. The ordinary-function contract deliberately does
not construct hidden call-site context. Direct built-in references in runtime
contracts execute with the function's supplied value.
The focused declaration and propagation contract is specified by
[Call-site Declarations](call-site-declarations.md).

Conditionals without a final `else` execute conditions in order and only the
first selected branch. All-false evaluation returns `()` without entering a
branch or registering its deferred work. Each selected direct body evaluates
its lines in order in an implicit cleanup region. Its result is evaluated once
before reverse-order cleanup, and transferred only after that cleanup finishes.
A final `let` or `defer` returns `()`. An explicit `begin` remains a separate
inner region: the trace for inner cleanup, subsequent branch work, and branch
cleanup is `inner`, `after`, `outer`. Postfix `?`, failure, and cancellation
unwind the entered branch before enclosing regions, skip later body lines,
and retain the same cleanup-failure precedence and handler restoration as
explicit cleanup regions. A cleanup-free branch region does not obstruct an
otherwise eligible direct self tail call. A branch with pending `defer` work
must retain that work until its recursive call returns and cannot use that
cleanup-free tail jump. The [`direct-conditional-bodies`](../../examples/specification/run/direct-conditional-bodies/)
checks this trace and early propagation; the failure-order and gated task
cancellation examples exercise unwinding through implicit branch regions. The
[source contract](source-surface.md#conditional-expressions) and
[`unit-conditionals`](../../examples/specification/run/unit-conditionals/)
define and check these observations.

`begin` expressions and `defer` statements pass parsing, static analysis,
checked-core readiness, and typed-IR readiness. Public run and test commands
execute reachable programs containing either form.

`defer Expr` registers the same cleanup as a block containing only `Expr`.
Registration captures referenced local bindings, but evaluates none of the
operand, including its callee and argument expressions. All operand evaluation
happens at cleanup. Capturing a value does not recursively snapshot mutable
resources reachable through it. A failure evaluating an argument therefore
occurs during cleanup, and remaining registrations are still attempted.
The short statement registers in the nearest enclosing cleanup scope without
introducing another enclosing region. The
paired timing example at `examples/specification/run/paired-defer-timing/`
checks `body`, `next_value`, `record_value` and the shadowing trace `second`,
`first` for both spellings.

Checked core and typed IR represent cleanup
regions, deferred blocks, and registration-time snapshots of referenced local
bindings. The JVM backend executes blocks that were reached and registered
exactly once in reverse registration order when a region completes normally,
postfix `?` propagates an `Err`, or a contract or runtime failure throws from
the region body. Abrupt exits unwind an inner region before its enclosing
region and do not run blocks after the failing expression. Every path uses the
registration-time snapshots. Cleanup registrations and effect-handler frames
unwind in reverse lexical nesting order.

Every registered cleanup runs even when an earlier cleanup fails. If the
region was successful, the first cleanup failure becomes primary after all
cleanup has run. If a contract failure, runtime failure, or cancellation was
already primary, it remains primary. A cleanup that propagates the same
failure as the primary does not add a related note for that failure. New
notes from that cleanup still follow notes already recorded on the primary.

For a Veln diagnostic, a related failure precedes the notes from its own
unwind. Those nested notes precede the next related failure at the same
level. A failure observed again through `task::join` has the same origin even
if the new propagation carries different cleanup notes. Each origin
contributes its message only at its first occurrence as the primary failure
or as a related note. A repeated occurrence can still contribute new nested
notes at that point in the sequence. For example, if a cleanup fails and its
own defer rejoins the task responsible for the primary failure, a new note
from that rejoin is reported after the cleanup's failure, not at the start
of the related notes.
Independently raised failures remain distinct even when their messages match.

This rule applies to [HTTP/2 service](http2.md#connection-drivers-and-services)
close failures and to cleanup notes carried by a returned `Err(JoinError)`.
[Human `run`](command-run.md#human-output-and-errors) prints the resulting
sequence as related cleanup lines;
[run JSON](run-json.md#runtime-failures) exposes it in `error.related`.
When the JVM instead prints a host stack trace, the suppressed failures stay
in that output.

`task::cancel` requests cancellation without waiting for cleanup.
`task::join` waits for the worker to leave its cleanup regions before
reporting the worker's cancellation. When a worker failure propagates through
join, cleanup in the joining task can add notes to that propagation without
changing the worker's stored failure or its notes. If the joining task itself
fails with that propagation, its own joiners observe those added notes. A
join that reads the original worker's outcome still observes only that
worker's failure and its notes. Cancellation of the task performing the join
can instead unwind that task without waiting for the worker.
See the [join outcome rules](effects.md#concurrency-calls).
The backend transfers a successful `begin` value only after that region's
cleanup completes.

### Ordered handler lists

Terminated multiple-handler expressions retain one ordered handler-entry list
through checked core and typed IR. Their runtime behavior is equivalent to
nested single-handler expressions. The first source entry is the outermost
runtime frame. The JVM therefore evaluates outer context
arguments before inner context arguments, enters every frame before the body,
preserves the expression or handled-block result, and unwinds inner frames
before outer frames. If a later context propagates an `Err` with `?` or fails
abruptly, the already-entered frames unwind before control leaves the list.
The equivalent nested single-handler form has the same context trace, skipped
later contexts and body, and restored surrounding handler. The checked
[`multiple-handler-order-and-results`](../../examples/specification/run/multiple-handler-order-and-results/)
case exercises both body forms, ordered context evaluation, inner shadowing,
and non-unit result preservation through JVM execution. The checked
[`multiple-handler-context-failure-restoration`](../../examples/specification/test/multiple-handler-context-failure-restoration/)
case compares the flat and nested context-failure paths through the JVM
backend. The standard-library companion also compares provider capabilities
captured by equivalent flat and nested forms and invoked after the supplying
list exits. Its direct byte-transfer companion runs the corresponding read,
write, positional-read, and positional-write validation through a terminated
handler list while preserving the specified dispatch and reply outcomes. The
[filesystem and byte IO specification](standard-library-filesystem-io.md#provider-bound-dispatch)
owns their source-visible dispatch and outcome contract. Cleanup registered by
handler frames follows the same complete-list unwind. Every inner-to-outer
cleanup runs after a successful body even when an inner cleanup fails; the
first cleanup failure becomes primary and later failures are ordered related
failures. An existing contract or runtime failure
remains primary while every cleanup failure is attached in execution order.
Only after the complete list unwinds does the surrounding handler become active
again. The checked
[`multiple-handler-cleanup-failure-precedence`](../../examples/specification/test/multiple-handler-cleanup-failure-precedence/)
case compares those flat and nested outcomes through scoped Veln host fakes and
JVM execution.
The same ordered frames are inherited when the handled body creates a child
task. The child can dispatch distinct nominal effects to inherited outer and
inner frames, while a repeated effect dispatches to the inherited innermost
frame. Cancellation unwinds a child-local frame before cleanup resumes with
both distinct inherited frames and the repeated-effect dispatch still active.
Joining that child does not alter the parent's handler stack. The parent
continues under the list's innermost repeated-effect frame until the list
exits, then observes the surrounding frame. The checked
[`multiple-handler-child-cancellation-restoration`](../../examples/specification/test/multiple-handler-child-cancellation-restoration/)
case compares the flat-list and nested-single-handler traces through the JVM
backend. A focused JVM effect-injection check separately withdraws the child's
copied innermost repeated-effect frame and observes the copied outer frame. It
also verifies that this child-local probe leaves the parent's innermost
dispatch unchanged.

Integer remainder evaluates the left operand once and then the right operand
once. A failure in the left operand prevents evaluation of the right operand.
A zero divisor discovered at runtime raises `runtime.remainder_by_zero` and
stops execution before later expressions while registered cleanup unwinds.
Human output reports `remainder divisor is zero` at the divisor span and
identifies the complete operation in a related note. Earlier output remains
observable. The [operator specification](types.md#operators-and-diagnostics)
defines the signed result, and [run JSON](run-json.md) defines the structured
failure projection. The same runtime behavior applies when `%` is evaluated
inside a runtime-required `require`, `ensure`, or `invariant` predicate. In
those predicates a literal zero divisor is rejected during analysis, as specified by
[contracts](contracts.md#predicate-usage-and-validation).

## Cleanup limits

Registered cleanup is guaranteed only while the Veln task, JVM, and executing
machine continue to run. Host-process termination, virtual-machine
termination, or loss of the executing machine can prevent cleanup from
running. Cleanup is lexical execution, not garbage-collection finalization.
Cleanup does not recover or replace an existing contract or runtime failure.

`defer` does not implicitly close or flush a value. A deferred block must call
the required operation explicitly and handle a meaningful close or flush
result explicitly. The language does not define a disposable
interface, destructor protocol, or automatic resource-management convention.
`begin` defines a cleanup region; it does not add rescue, ensure, or exception
syntax.

An uncaught JVM exception or error from the selected run or test entry is
reported on standard error and terminates the process with a nonzero status,
even when spawned tasks are still waiting. A fatal host error such as stack
exhaustion does not guarantee completion of task cleanup.

## JVM classfile limits

The JVM backend emits classfile artifacts and invokes the selected entry. Java
source generation and Java source compilation are outside the command contract.

The backend checks the constant-pool capacity of each class and the
65,535-byte modified UTF-8 limit of each constant-pool string. It checks each
method's code length (at most 65,535 bytes) and declared `max_stack` (at most
65,535 slots). It also checks that short branches in program methods have
byte displacements in `-32,768..=32,767`, measured from the branch opcode.
When generation returns an error for one of these limits, the command reports
a generation error without launching Java. Passing source analysis does not
guarantee successful generation. The generation checks do not replace JVM
verification: for example, checking the declared `max_stack` fits in the
classfile does not establish that the instructions fit within that stack.

The constant-pool capacity applies per class, not to the number of located
division sites across the program. Short calls to per-site division helpers
save method bytes but consume constant-pool entries. If a class has pending
helper calls and exceeds the pool limit at linking or final validation, the
backend can retry the combined class before splitting functions across
classes. This retry does not require a large division-rooted expression.
A program with located divisions can also retry across multiple classes after
a method-code or short-branch limit failure. Each method must still fit its own
limits.

After splitting, a class that hits a limit can retry with lower pool indexes
for constants whose short loads were identified in the combined attempt.
The retry reserves space only for the constants that the split class uses.
A class with a single program function can also retry its method layout if
it still exceeds the pool limit.

The backend can move parts of a straight-line division expression, including
module-value reads, into separate methods. The moved divisions can use inline
location tokens without using a constant-pool entry per site. Smaller parts
can also be worth moving if doing so removes enough helper references. If
inline tokens make the caller exceed its code or short-branch limit, the
backend can move eligible straight-line parts of the caller to reclaim that
space. These parts can contain mixed trees of direct calls, ordinary `Int`
divisions, integer additions, and integer negations. A direct-call tree can
be moved even if its divisions occur only in its leaves.

The method must fit both the total code limit and every short branch's
displacement limit. Moving code outside the interval between a branch and
its target can shorten the method without shortening that displacement. If
moving eligible code inside the interval does not save enough bytes, the
backend can keep fixed-width calls to division helpers there while using
inline tokens elsewhere. This can avoid paying for a helper at every site.
The caller, the moved code, and the class with its linked calls must all fit
their respective limits. The backend does not guarantee a fitting layout for
every expression.

These layouts preserve left-to-right operand evaluation, including when an
operand reads a module value. Splitting code does not change module
initialization, entry selection, or the cleanup and source ranges of a located
division failure. The JVM stack limit still applies; Veln does not guarantee
a particular maximum recursion depth.

When deploying generated classfiles directly, keep all emitted artifacts on
the classpath under their emitted names, including supporting classes and
any division location metadata. If the location metadata is absent, an
uncaught division by zero still exits with status 1, but the JVM reports the
arithmetic failure without a Veln diagnostic ID or source ranges. Additional
artifacts for a split layout or for division locations do not reduce the
filename space available to the custom program class name. All generated
filenames remain subject to the filesystem's limits.

Runtime contract predicate source is split across valid constant-pool strings
and reconstructed without changing the diagnostic text. A predicate is
therefore not rejected solely because its complete source exceeds the per-string
modified UTF-8 limit; the method and class-wide limits still apply.

Module immutable-value materialization splits admitted strings and initializer
trees before those per-entry, per-method, and class-wide constant-pool limits
apply. It also isolates construction resources for initializers that share
declaration storage.
Deeply nested finite module-value initializers do not consume native compiler
or JVM call stack in proportion to their nesting depth. The focused JVM backend
test generates, executes, observes, and releases recursive ADT initializers on
bounded compiler and JVM stacks.

## Runtime values and host effects

`ByteChunk`, `ByteView`, `StreamInput`, `DecodeStep<T>`, `DecodeReadiness`,
`DecodeError`, `EncodeStep<TState>`, and `EncodeError` are immutable
source-visible values. Byte and view helpers are pure; invalid values,
malformed compact hex, out-of-range counts or ranges, truncated fixed-width
reads, schema mismatches, and conversion overflow return typed failures while
preserving their inputs.

On the JVM, `byte_take`, `byte_drop`, and `byte_view_to_chunk` can share an
immutable backing range. Repeatedly dropping one-byte prefixes performs work
linear in the original chunk length. A non-empty derived chunk retains backing
capacity no greater than four times its logical byte count, and an empty
derived chunk retains no backing elements. The deterministic byte-chunk slice
harness counts created ranges and copied elements and inspects retained
capacity; it does not use wall-clock timing.

`byte_chunks_produce(chunks, budget)` emits only whole chunks that fit the
`ByteCount` budget, preserves order, reports the produced count, and returns
the unproduced suffix. It does not mutate the input list or chunks.

`net` and `time` are host effects. Socket handles, deadlines, cancellation,
monotonic clocks, and wall-clock acquisition remain in the host runtime. A
wall-clock read crosses that boundary as one normalized `WallTime` record with
integer `unix_seconds` and `nanosecond` fields. The default reads the real host
wall clock; a scoped Veln clock handler can replace it deterministically. Wall
time can move backwards and is not used for deadline ordering. The
normalization guarantee belongs to the boundary result, not to independently
constructed records that have the same structural fields. A handler result
whose normalization would exceed the `Int` seconds range is a runtime failure.

At the JVM cancellation boundary, host values for `CancelOwner` and
`CancelToken` are distinct. A malformed owner argument fails with
`expected cancellation owner`; a malformed token argument fails with
`expected cancellation token`. Rejected host calls do not change cancellation
state. These checks defend host integration and do not provide a token-taking
cancel overload to Veln source. The
[time boundary](effects.md#network-and-time-boundary-calls) owns the public
capability and shared-state contract.

At the JVM time boundary, interrupting a cancellable wait without cancelling
its containing task returns `CancellableWaitOutcome::Interrupted`. The runtime
restores the host thread's interrupted status and does not change the
`CancelToken` cancellation state. Task cancellation instead unwinds through
registered cleanup and does not return an ordinary wait outcome. The
[effect-boundary specification](effects.md#network-and-time-boundary-calls)
owns the complete outcome and precedence contract.
The exported `std::net` module exposes opaque `net::Listener` and `net::Stream`
aliases for the host resources. `net::listener_address` returns a typed
`net::Endpoint` for a listener. `net::local_address` and `net::peer_address`
return typed endpoints for a stream. These queries do not transfer host
handles, close resources, or change ownership.

A listener accepts streams until clean listener end or a host failure.
`net::read` returns a typed `net::ReadOutcome` or `net::NetError`. Injected
network handlers can return separate chunks; default host socket reads follow
the bytes available from the socket and do not preserve peer write boundaries.
`net::write_all` preserves cumulative committed progress for one chunk and
retries only uncommitted suffixes until completion, the first typed failure,
or an invalid provider count. Its typed outcome distinguishes exact failure
progress from the known lower bound after an invalid reply. Stream close and
listener close are explicit ownership operations. Read shutdown preserves
write ownership and makes blocked or later reads return `Closed`; write
shutdown makes blocked or later writes return `Closed`. A closed handle remains
invalid, and operations through it return typed failures without reopening the
resource. Loopback and remote
connections use the same source-visible result shapes. The default transport
binds and connects real host sockets. The complete source-level operation and
failure contract is specified by
[Standard-library Networking](standard-library-networking.md).

Host listen, connect, accept, read, write, shutdown, stream-close, and
listener-close failures expose one structured transport payload. It retains
operation and category, known endpoints and owned identity, lifecycle phase,
input/output/ownership commit facts, and the related platform cause. Failures
before a commit, after input consumption, after output commit, after stream
close, and through a stale handle remain distinguishable.

The cancellable receiver-list adapter observes routed, timed-out, and
cancelled outcomes before producing adapter actions. It uses channel-routed
`StreamInput` values and preserves adapter trace identity and event order.
`stream_adapter_drain_actions` drains one accepted stream and writes only
`SendBytes` payloads in list order through its private host-network
adapter, and leaves stream and listener closure to its caller.
`stream_adapter_accept_loop` accepts, drains, writes,
closes each stream once, and closes the listener after clean end.
`stream_adapter_drain_actions_until_cancellable` uses the supplied `Deadline`
and `CancelToken`; deadline and cancellation are ordinary outcome values,
while host writes remain transport failures. A read failure stops the
cycle before later routing or cleanup actions.

For a concurrent stream service that drains in acceptance order, retain each
accepted `NetStream` with its `Task<Result<HandlerOutput, String>>`, then join
that list in order and close each owned stream. To stop after a handler or join
failure, the service must explicitly cancel and join pending tasks and close
their streams. This orchestration belongs to the source program; task failure
or cancellation does not automatically close caller-owned listeners,
streams, standard input, or undo completed writes.

`transport::net::net_stream(stream)` adapts a caller-owned `net::Stream` to the
`DuplexStream` interface and retains `net::IO`. `read_chunk()` returns
`Ok(Some(ByteChunk))` for non-empty data, `Ok(None)` for clean end, and the
unchanged typed network error for failure. A successful empty read is a typed
non-progress error. `write_chunks(chunks)` completes each chunk in list order
through `net::write_all` and projects either failure outcome to its terminal
unit/error boundary. The adapter does not expose byte progress, listen,
connect, accept, close, or shut down the stream.

HTTP/2 connection drivers own only the core state and caller-owned duplex
interface. The client writes its preface and initial SETTINGS before reading;
the server writes its initial SETTINGS before reading. Closed entry state
returns without I/O. Protocol failures are typed core failures. Duplex read
and write failures are distinct typed transport failures at the direct
connection and application boundaries. Detailed HTTP/2 frame, HPACK,
connection-state, and service contracts are specified in [http2.md](http2.md).

`serve_connection` maps one callback boundary to the HTTP/2 driver and
preserves the callback effect row. `serve_tcp` owns the listener, accepted
streams, and connection tasks. `request_endpoint_sequence` owns its client
streams and request tasks. Both services use the standard network duplex
adapter under the caller's `net::IO` handler.

The [HTTP/2 service specification](http2.md#connection-drivers-and-services)
distinguishes a returned join result from a runtime failure propagated from
the worker's completed outcome. Only the latter triggers the protected close
attempts. Those attempts run before the service propagates the worker's
diagnostic and do not add notes to a task's stored failure.

`request_endpoint_sequence_tcp` preserves that service contract and installs
`net::system()` for its client scope. Its callers supply host `net`, `time`,
and `concurrency` effects instead of a `net::IO` handler. Direct protocol
drivers, the duplex adapter, the lower client service, and `serve_tcp` do not
install that production client boundary.

## Schema execution

- Every exact-width unsigned primitive from `uint8` through `uint64be` and
  `uint64le` decodes to `Int` and accepts `Int` on encode. This holds for
  direct, repeated, anonymous-record, nested, closed-dispatch,
  extension-dispatch, explicit-operation, and derived-helper paths.
  Endianness changes byte representation only; bit zero remains the decoded
  value's least-significant bit in both byte orders.

- Explicit schema decode expressions lower to the generated decode-step
  boundary for the referenced eligible binary schema. They use the supplied
  `ByteView` as bounded input and the supplied `ByteOffset` for consumed-count
  and diagnostic offset accounting, returning `DecodeStep<T>` for the
  schema-local visible record shape. Public schema aliases lower through the
  same generated boundary as the aliased schema. The HTTP/2 frame header
  schema exposes the visible record fields `length`, `kind`, `flags`, and
  `stream_id` through this path; its representation-only reserved bit is
  omitted from the decoded record and still reports
  `schema.reserved_bits_mismatch` at `Http2FrameHeaderWire.stream_reserved`
  when set. When bounded input ends at a field boundary before the next field
  starts, explicit decode returns `NeedMore(NeedBytes(total_schema_width))`;
  when bounded input ends after at least one byte of the current field has
  been consumed, explicit decode returns `Invalid(WithoutReason(...))` with
  `schema.truncated_field`, the field path, and the explicit base offset.
  Hand-written decode boundaries validate `Decoded(value, consumed)` against
  the supplied `ByteView`; a negative consumed count or a count larger than the
  view length returns `Invalid(WithReason(...))` with
  `codec.consumed_count_invalid`, the supplied view length, the actual
  consumed count, and no retryable readiness.
- Explicit schema encode expressions lower to the generated encode boundary
  for the referenced eligible binary schema. They typecheck the supplied value
  against the schema-local visible record shape and return
  `Result<ByteChunk, EncodeError>`. Public schema aliases lower through the
  same generated boundary as the aliased schema.
- Explicit schema validation evaluates its erased base-record value once and
  then its `ByteOffset` once. Runtime checks follow field declaration order in
  the selected schema, recursively through anonymous records, and recursively
  in each composed format-neutral child. `Option` and `Result` visit only the
  actual constructor payload. A source ADT also visits only its actual
  constructor. It visits that constructor's refinement-bearing payloads in
  declaration order and skips absent payloads, including every payload of a
  nullary constructor. The mismatch path appends the constructor name and then
  either the declared payload field name or the zero-based positional payload
  index. Direct and mutual recursive source-ADT values follow the same
  constructor and payload order. Every finite value occurrence is checked;
  revisiting the same recursive validation shape does not skip a later value
  occurrence. A constructor refinement on an outer ADT occurrence is checked
  only at that occurrence. A recursive payload declared as the unrefined ADT
  may use any of its constructors, while refinements in instantiated generic
  arguments are still checked at their payload positions. A constructor
  refinement explicitly written on the recursive payload is checked at that
  payload occurrence and again at every later occurrence reached through the
  same refined payload declaration. On the JVM, deep
  finite values retain this behavior without using the host call stack, and
  temporary allocation grows linearly with the number of visited recursive
  value occurrences. Lists and vectors can return the first mismatch without
  allocating traversal work proportional to the unvisited tail. They visit
  elements in increasing
  index order. Dictionaries visit values in ascending lexicographic order of
  the keys' UTF-8 bytes. Nested and repeated container positions are all
  visited. Each refinement accepts constructors in its source-ADT declaration
  order. Success returns the identical root record value in `Ok` with the
  recursively refined static type. The first excluded constructor returns
  `Err(WithReason(...))` with
  `schema.variant_refinement_mismatch`, the exact supplied offset, and a JSON
  Pointer formed from the terminal schema declaration followed by every
  containing composed or anonymous-record field, decimal collection index, or
  dictionary key, source-ADT constructor, named or positional payload, and the
  rejected position. Pointer tokens escape `~` as
  `~0` and `/` as `~1`; selecting a public alias does not replace the terminal
  declaration root. A negative supplied offset fails before field traversal
  with `schema.validation_offset_invalid` at the schema root. Validation
  performs no byte I/O and does not invoke a schema decoder. After all
  reachable refinements succeed, predicate evaluation visits fields in
  declaration order. A composed child's field and schema predicates run before
  the predicate on its containing field. Each schema-level predicate runs
  after that schema's field predicates. The first failed predicate returns
  `schema.validation_failed` with the supplied offset. Its path starts at the
  terminal schema declaration and follows the containing fields to the field
  or schema occurrence that owns the predicate. For example, the path is
  `/Parent/child/value` for the child's `value` predicate, `/Parent/child`
  for the child schema's predicate, and `/Parent` for the root schema's
  predicate. Schema predicates evaluate integer bitwise operations with
  signed 64-bit two's-complement behavior. A dynamic shift count outside
  `0..63` stops execution with `runtime.invalid_shift_count`; it does not
  return a schema validation `Err`. Schema predicates are outside the
  [ordinary constant-divisor check](types.md#constant-integer-divisors):
  `value / (1 - 1) > 0` is admitted when `value` decodes as `Int`. If a
  divisor evaluates to zero, explicit validation returns `schema.validation_failed`
  with the same offset and path rules and a reason that identifies predicate
  evaluation failure. No host arithmetic exception escapes. The predicate
  boundary check in
  `examples/specification/check/integer-zero-divisor-predicate-boundaries/`
  verifies admission of the computed divisor. Predicate references retain
  decoded `Int` or `Bool` values. A `Bool` reference can be the predicate or
  an operand of Boolean equality and Boolean operators. Other decoded value
  types, including `String`, `Float`, and source ADTs, are rejected during
  schema analysis rather than being converted or failing during runtime
  predicate evaluation.
  The checked
  [`schema-runtime-refinement-predicate-order`](../../examples/specification/run/schema-runtime-refinement-predicate-order/)
  case covers refinement precedence, predicate order, integer and Boolean
  evaluation, division failure, paths, and successful value preservation. The
  checked
  [`schema-runtime-refinement-predicate-invalid-shift-json`](../../examples/specification/run/schema-runtime-refinement-predicate-invalid-shift-json/)
  case covers the dynamic shift failure. The checked
  container traversal and ordering behavior is exercised by
  [`schema-runtime-refinement-validation-containers`](../../examples/specification/run/schema-runtime-refinement-validation-containers/).
  Source-ADT traversal and human and JSON path projection are checked by
  [`schema-runtime-source-adt-validation-human`](../../examples/specification/run/schema-runtime-source-adt-validation-human/)
  and
  [`schema-runtime-source-adt-validation-json`](../../examples/specification/run/schema-runtime-source-adt-validation-json/).
  Regular recursive traversal and its complete deep payload path are checked by
  [`schema-runtime-recursive-source-adt-validation`](../../examples/specification/run/schema-runtime-recursive-source-adt-validation/).
  JVM integration coverage compares successful recursive chains at depths
  2,000 and 4,000 after warm-up, rejects allocation growth above three times,
  checks an explicitly refined recursive edge, and checks index-zero mismatches
  with million-element list and vector tails under a 64 MiB heap.
- Schema-owned generated binary decode helpers read fields in declaration
  order, return the schema-local visible record shape, and lower through the
  general JVM schema codec. Fixed schema layouts are not supplied as standard
  prelude runtime helpers.
- Consecutive visible `UInt1` through `UInt7` fields whose widths complete
  one, two, three, four, five, six, seven, or eight big-endian bytes are
  packed into the shared storage unit in declaration order. Decode exposes
  ordinary `Int` fields, encode accepts the same schema-local visible record,
  and truncation reports `schema.truncated_field` at the packed visible field
  path corresponding to the missing input position.
- Format-neutral generated decode helpers for schemas without a `format`
  clause accept a schema-local visible record shape and return
  `Result<T, String>`. The helper returns the supplied record on success and
  is limited to recursive format-neutral visible shapes made from scalar
  leaves, anonymous record fields, `Option<T>`, `List<T>`, `Vec<T>`, and
  `Dict<String, T>`. `Result<Ok, Err>` is supported when both payloads are
  recursive format-neutral visible shapes. Same-module source ADTs and public
  imported source ADTs referenced through written `use` paths are supported in
  the same positions when every constructor payload is a recursive
  format-neutral visible shape; the helper preserves the source ADT value
  shape through the pass-through boundary. An eligible singleton or
  finite-set refinement remains in both the helper parameter and successful
  `Result` type through supported containers, anonymous records, and composed
  format-neutral schemas. The supplied record must be assignable to that
  refined parameter. A base ADT or an excluded constructor at a refined
  position fails static checking with `type.mismatch`.
  A schema that declares the base ADT retains the base type in its successful
  result; the constructor observed at runtime does not strengthen that result.
  On success the helper returns the same value. It performs no runtime
  refinement check and introduces no wire representation. Helper visibility
  follows the [schema-operation rules](source-surface.md#schema-operations):
  an exact test companion may call an explicitly imported private target
  helper whose signature contains a private refinement, but a public helper
  signature cannot expose a private constructor and ordinary importers gain no
  private access.
- A representation decoder can produce a refined ADT only when it directly
  constructs an admitted variant or can inspect and validate the decoded ADT
  tag. A `format binary` schema selects a generated representation decoder.
  That decoder cannot establish a finite ADT refinement written in one of its
  fields, so analysis rejects the innermost such resolved target with
  `schema.variant_refinement_decode_unsupported` before execution. Merely
  observing a constructor tag does not strengthen a decoder result declared as
  the base ADT. Format-neutral generated decode helpers are the supported
  contrast: their refined parameter statically requires the caller to supply
  an admitted value, and the typed pass-through result retains that refinement
  without inspecting a runtime tag.
- Format-neutral generated encode helpers for schemas without a `format`
  clause accept the schema-local record defined by the
  [format-neutral field eligibility rules](source-surface.md#format-neutral-fields)
  and return `Result<T, String>`. An eligible singleton or finite-set
  refinement of a source ADT remains refined in the helper's input and
  successful result through supported containers, anonymous records, and
  composed format-neutral schemas.
  The helper accepts an admitted constructor. A base ADT or an excluded
  constructor at any such refined position fails static checking with
  `type.variant_mismatch`, including when the refined position is supplied by
  a list or vector literal, dictionary literal, or `Some`, `Ok`, or `Err`
  payload inside the record. An unrelated nested type difference remains
  `type.mismatch`. Assigning a generated encode helper to an immutable local
  binding preserves this schema-boundary checking when the binding is called;
  assigning an ordinary function with the same visible parameter shape does
  not acquire it.
  The helper returns the supplied record on success and does not produce binary
  bytes, so an admitted refined value has the same representation as the
  corresponding base-ADT encode path. Checked runtime and diagnostic evidence
  covers singleton, union, nested-container, and pass-through behavior, plus
  direct, nested-container, and composed-schema rejection of base and
  excluded-constructor values. Helper visibility follows the
  [schema-operation rules](source-surface.md#schema-operations): an exact test
  companion may encode through its explicitly imported private target schema,
  including a schema-local private refinement, without making that helper
  available to ordinary importers or through a public schema boundary.
- Repeated fields written as `[Payload; count]` normalize to the same generated
  decode and encode helper behavior as `Repeat(count, Payload)`, with the
  payload before `;` and the count expression after it. The count expression
  uses the same earlier-field and arithmetic forms accepted by `Repeat`.
  Lowercase exact-width `uint...` payloads written in legacy
  `Repeat(count, Payload)` fields normalize to the same generated decode and
  encode helper behavior as the matching canonical repeated-field payload.
  Lowercase `uint... reserves <value>` payloads written in legacy
  `Repeat(count, Payload)` fields validate the declared reserved value at each
  repeated element during decode, emit that value once per count during encode,
  append the repeated element index to mismatch and truncation diagnostics, and
  do not expose a visible list field.
  Repeated `ByteView(left_length - right_length)` payloads expose
  `List<ByteView>` and report truncation with the repeated element index.
  Repeated nested payloads may name a same-module recursive binary schema when
  that nested schema already exposes a finite same-module recursive dispatch
  helper shape through a length-bounded field and a non-recursive primitive base
  case. The repeated field exposes `List<NestedRecord>` using that finite
  nested schema-local visible record shape, and failures inside a recursive
  repeated element preserve the repeated field path, element index, nested
  schema names, and failing nested field path.
- Schema composition fields consume or pass through the resolved target schema
  in place and expose its visible record only beneath the containing field
  binding. Format-neutral targets preserve their nested record through decode
  and encode; binary targets consume and emit their nested representation in
  field order. Later expressions resolve explicit paths into earlier composed
  records. A format-neutral composed target runs its field predicates and
  schema validation before the containing schema continues validation. Nested
  field and schema predicates retain checked `Int` and `Bool` operands in both
  generated decode and encode helpers. A false `Bool` predicate reports
  `schema.validation_failed` at the nested field or schema path. The checked
  [`schema-composition-format-neutral`](../../examples/specification/run/schema-composition-format-neutral/),
  [`schema-composition-format-neutral-decode-bool-field-failure`](../../examples/specification/run/schema-composition-format-neutral-decode-bool-field-failure/),
  [`schema-composition-format-neutral-encode-bool-field-failure`](../../examples/specification/run/schema-composition-format-neutral-encode-bool-field-failure/),
  [`schema-composition-format-neutral-decode-schema-predicate-failure`](../../examples/specification/run/schema-composition-format-neutral-decode-schema-predicate-failure/),
  and
  [`schema-composition-format-neutral-encode-schema-predicate-failure`](../../examples/specification/run/schema-composition-format-neutral-encode-schema-predicate-failure/)
  cases cover successful Boolean preservation and nested field and schema
  rejection in both directions. Nested
  decode and encode failures retain the containing schema and binding before
  the target schema path, and neither direction commits a partial containing
  value or byte sequence. A failed nested attempt does not affect a later
  successful call.
- Anonymous record fields in `format binary` schemas consume their exact-width
  unsigned primitive leaves in source order and expose the nested anonymous
  record shape at the field. Anonymous records may recurse when all leaves are
  exact-width unsigned primitives, and a record may contain sibling nested
  anonymous record fields at the same level. Truncation inside the anonymous
  record preserves the outer field segment and appends every anonymous record
  field segment down to the failed primitive.
- Generated binary schema encode helpers accept anonymous record fields whose
  leaves are exact-width unsigned primitives, write leaves in declaration
  order with each primitive's byte order, and preserve nested anonymous record
  field segments in `schema.encode_value_unrepresentable` paths.
- Dispatch payload cases written with lowercase exact-width `uint...` primitive
  spelling normalize to the same generated decode and encode helper behavior as
  compatible upper-case exact-width payload spelling.
  Byte-aligned lowercase `uint... reserves <value>` dispatch payloads validate
  the fixed payload bytes during decode, emit those bytes during encode, and
  expose `()` as the payload value. Direct subbyte spellings from
  `uint1 reserves 0` through `uint7 reserves 127` consume one payload byte
  when the reserved value fits the declared width, validate the high-order
  payload bits, emit the declared reserved value in that storage byte during
  encode, and also expose `()` as the payload value.
- Closed and extension dispatch payload cases may name an eligible same-module
  or public imported nested binary schema. Nested payload schemas expose their
  schema-local visible record shapes through the same generated decode and
  encode helper boundary as ordinary nested schema fields, including
  length-bounded `ByteView(left_length / right_length)` fields whose operands
  are earlier visible `Int` fields in the nested payload schema.
- Closed dispatch payload schemas may decode bounded repeated fields whose
  payload is an eligible nested binary schema. Truncation inside a repeated
  nested payload preserves the parent dispatch field path, the selected nested
  payload schema, the repeated element index, and the nested field path. The
  nested failures preserve their parent path, selected schema, element index,
  and nested field path.
- Same-module recursive dispatch payload cases expose a finite primitive
  payload shape when the recursive dispatch field is length-bounded and has a
  non-recursive primitive base case. Decode helpers collapse recursive known
  payload chains to that primitive payload value. Encode helpers accept the
  same schema-local visible shape and can encode the primitive base case while
  preserving the usual dispatch length checks. A missing non-recursive base
  is rejected before a recursive helper is generated.
- Representation-only fields such as supported `ReservedBits(width, value)`
  and lowercase `uint... reserves <value>` layouts are validated and omitted
  from the decoded record.
- A direct `ReservedBits(width, value)` followed by `UInt8` uses one
  big-endian storage group when the width is positive and non-byte-aligned,
  the value fits the width, and the group with trailing padding fits in at
  most eight bytes. Decode and encode omit the reserved field, expose the
  visible byte, consume the full padded group, and report truncation or
  `schema.reserved_bits_mismatch` at the declared field paths. Boundary
  failures retain their declared field paths.
- Generated `validate_<schema>` helpers accept the schema-local decoded record
  shape and check field-local `where` predicates plus the single schema-level
  `validate` predicate when present.
- Generated binary schema encode helpers accept the schema-local visible
  record shape, validate field-local and representation constraints, and write
  bytes through the declared schema layout. Lowercase reserved-bit fields emit
  their declared values and are omitted from the input record like compatible
  `ReservedBits(width, value)` fields.
- Direct visible big-endian `UInt16be`, `UInt24be`, `UInt31be`, and
  `UInt32be` helpers decode and encode their declared widths. Five-byte
  `UInt40be` and `UInt40le`, six-byte `UInt48be` and `UInt48le`, seven-byte
  `UInt56be` and `UInt56le`, and eight-byte `UInt64be` and `UInt64le` helpers
  do the same in their declared byte order. The source-visible
  `byte_read_u56_be`, `byte_read_u56_le`, `byte_write_u56_be`, and
  `byte_write_u56_le` helpers expose the corresponding seven-byte operations.
- Representation-local generated schema encode failures that cannot write a
  supplied value, repeat count, or length-bounded `ByteView` use
  `schema.encode_value_unrepresentable` while preserving the existing
  `EncodeError` field path and reason shape. Hand-written codec
  `EncodeError(...)` values may still use codec-owned ids.
- Representation-local generated schema dispatch encode failures use
  `schema.dispatch_unknown_tag`, `schema.dispatch_length_mismatch`, and
  `schema.dispatch_mismatch` for unknown closed-dispatch tags, extension
  dispatch payload length mismatches, and extension dispatch tag/payload
  mismatches. Compatibility-only hand-written `EncodeError(...)` values may
  still use the corresponding `codec.dispatch_*` ids.
- Projection between a schema-local record and a domain value is ordinary Veln
  source at the caller or schema-operation boundary.
- Schema-level `map to` clauses are rejected by the parser before execution.
  Schema-level rejection is reported before execution.

## Codecs and protocol adapters

Source-level `codec` and `pub codec` declarations are rejected before
execution. Decode and encode entry points are ordinary functions or explicit
schema operations. Compatibility diagnostic identifiers under `codec.*` remain
available where compatibility values expose them; they do not add a new source
declaration form.

Byte decoders may return `codec.trailing_input` when a caller explicitly
requires full consumption. Decoders do not reject trailing bytes by default.
`WithReason` and `DecodeStep::Invalid` preserve consumed,
available, and remaining byte counts when those counts are known. A rejected
decode or encode returns no committed value or bytes; a `DecodeStep` readiness
result may instead request more input as part of its public partial-read
contract. Successful incremental encoding can return `EncodeStep::Partial`
with output chunks, a produced count, and continuation state; partial output
is not itself an encode failure.

An ordinary Veln decoder can narrow its successful value by matching a
`DecodeStep` or `Result` and applying `validate Schema from value at offset`
only to `Decoded` or `Ok`. A successful wrapper preserves the decoded value,
consumed count, input bytes, and any trailing bytes. It returns validation
failure as `Invalid` or `Err` without publishing a refined value. `NeedMore`
readiness and an existing `Invalid` or `Err` are returned unchanged and do not
run validation. Predicate failure for either an integer or Boolean field, and
predicate evaluation failure including division by zero,
uses the same typed `Invalid` or `Err` wrapper and preserves the input bytes.
This composition does not add wire mapping or weaken generated
binary-schema refinement rejection. The checked
[`schema-runtime-refinement-decoder-composition`](../../examples/specification/run/schema-runtime-refinement-decoder-composition/)
case covers success, excluded constructors, predicate failure, malformed and
truncated input, predicate evaluation failure, both readiness forms, consumed
counts, and unchanged input. The checked
[`binary-schema-predicate-division-by-zero-json`](../../examples/specification/run/binary-schema-predicate-division-by-zero-json/)
case confirms that the retained binary-schema predicate path also contains
division failure inside a Veln result.

The production HTTP/2 HPACK API is authoritative for prefixed integers,
Huffman strings, static and dynamic tables, table-size updates, indexed and
literal fields, and complete header blocks. Its immutable transitions and
typed failures are specified in [http2.md](http2.md). The execution boundary
does not duplicate those rules.

Compatibility fixture adapters expose these callable helpers: static indexed
and static-name literal forms, bounded raw or Huffman values, dynamic indexed
and dynamic-name literal forms, table-size updates at the start of a block,
and finite header-block encode/decode. Their dynamic index and update limits
are bounded by the carried fixture table and its configured peer maximum.
Unsupported representations return `hpack.fixture.*` failures without output
or table mutation. These limits apply only to the compatibility helpers;
production callers use `http2::hpack`.

Compatibility fixture encoders preserve immutable input state. They emit only
complete header-field or header-block bytes, select a static exact match before
a literal fallback, and return no bytes when a name, value, representation,
dynamic index, table capacity, or Huffman input is unsupported. A successful
incrementally indexed literal updates the returned compatibility table; other
literal policies preserve it. Fixture dynamic-index and table-size failures
report the requested index or capacity and leave the input state unchanged.

The shared HTTP/2 header-list validator applies after production or
compatibility decoding. Its request, response, trailer, CONNECT, extended
CONNECT, size, and content-length rules are authoritative in
[http2.md](http2.md). A failed validation preserves HPACK, stream, and output
state.

Production schema operations and compatibility adapters preserve caller state
on every failure. A nested codec failure keeps its parent field path and
reports the absolute byte offset or field position available at that boundary.
Representational failures remain distinct from transport and protocol
failures.

## Observable output

Execution writes only committed byte chunks. A failed encode, rejected core
decision, or uncommitted action produces no bytes for that action. A host write
failure can occur after the host commits output; its commit facts and earlier
chunks remain observable. Earlier committed chunks remain observable when a
later action fails.
Output buffers preserve append order, expose chunk count and indexed chunks,
and can produce the concatenated byte sequence without changing stored chunks.

Command-facing protocol failures retain their stable identifier, operation or
transition source, byte offset, frame kind and stream where known, active-state
label, rule provenance, and preview or related cause. Human rendering keeps the
primary failed fact at its span; structured context belongs in related details.
Runtime transport failures remain transport failures and are not converted to
protocol or application failures. When `net::system()` converts a failed host
`listen` or `connect` into a typed `NetError`, the JVM carries the transport
facts for that pre-commit attempt with the value. If that error becomes the
selected entry result, command reporting observes the transport failure rather
than degrading it to a generic rendered result value.

## References

- JVM cancellation publication and malformed-value rejection:
  [`CancellationCapabilityHarness.java`](../../crates/veln-backend-jvm/test-support/CancellationCapabilityHarness.java).
- JVM build-boundary tests check older, unsuccessful, wrong-tool, and
  conflicting `javac` probes. They also check that a compiler selected through
  a relative `PATH` entry performs both the probe and `--release 25`
  compilation in
  [`build_boundary.rs`](../../crates/veln-backend-jvm/src/tests/build_boundary.rs).
- The checked
  [`run`](../../examples/specification/run/java-modern-underscore-rejected-json/)
  and
  [`test`](../../examples/specification/test/java-modern-underscore-rejected-json/)
  cases reject a modern underscore version before cache preparation or entry
  launch and preserve the command-owned JSON error shape.
- Class-builder tests require `ClassBuilder::finish()` to succeed for selected
  branch, exception-handler, long straight-line, and unreachable-branch inputs,
  including a converging unreachable graph checked by Java 25 with
  `-Xverify:all`, or to return the expected bounded backend failure for an
  oversized method, in
  [`class_builder.rs`](../../crates/veln-backend-jvm/src/classfile/class_builder.rs).
- `crates/veln-backend-jvm/src/tests/division_codegen.rs`
  checks verification and exact source ranges near method and branch limits,
  including in split programs with a caller that has many distinct callees.
  It checks normal run and reusable test dispatch across classes, including
  module value access, and distinguishes ordinary division from unlocated
  contract arithmetic in the same method.
- `crates/veln-backend-jvm/src/tests/division_codegen/narrow_loads.rs`
  checks successful generation and execution when shared constant-pool
  pressure would otherwise cause a branch or method to exceed its size limit.
  It checks exact failure ranges after a division-heavy prefix.
- `crates/veln-backend-jvm/src/tests/division_codegen/high_site_capacity.rs`
  checks successful nonzero division in a long method with many distinct
  callees after more than 65,536 preceding division sites. A zero divisor
  late in that method still reports the exact divisor and operation ranges.
- [`joint_capacity.rs`](../../crates/veln-backend-jvm/src/tests/division_codegen/joint_capacity.rs)
  checks a division tree near the method code limit whose distinct call and
  division helper references would exhaust a shared constant pool. Execution
  continues with a nonzero divisor; a binding-sourced zero reports both
  source ranges, preserves prior output, and runs deferred cleanup.
- Under full JVM verification,
  [`mixed_layout.rs`](../../crates/veln-backend-jvm/src/tests/division_codegen/joint_capacity/mixed_layout.rs)
  checks execution near the joint limits for module-value reads, small
  division expressions, and direct-call trees. Separate failure runs check
  operand order, cleanup, and exact divisor and operation ranges for moved
  and retained sites. The adjacent
  [`caller_limits.rs`](../../crates/veln-backend-jvm/src/tests/division_codegen/joint_capacity/mixed_layout/caller_limits.rs)
  checks call arguments containing integer addition and negation, and a
  method that must recover bytes both inside a constrained branch interval
  and elsewhere.
- The unit test in
  [`caller_space.rs`](../../crates/veln-backend-jvm/src/classfile/division_outlining/caller_space.rs)
  checks the planner's byte savings for overlapping short-branch intervals and
  the whole method, without emitting branch bytecode.
- `crates/veln-backend-jvm/src/tests/division_stack.rs` checks
  ordinary and contract arithmetic failures and worker join behavior
  in fresh interpreted JVMs on Linux x86-64. It also checks a located failure
  with throwable stack traces disabled.
- `crates/veln-backend-jvm/src/tests/constant_folding.rs` checks that
  the caller can continue with a non-cancelled join error whether
  the worker divided in an ordinary expression or directly in a contract
  predicate.
- The variadic run entry tests in
  [`entry_execution.rs`](../../crates/veln-backend-jvm/src/tests/basic_backend/entry_execution.rs)
  verify the exact method code limit on split and unsplit layouts. Both fail
  before launch with one additional variadic argument.
  The custom class name regressions in
  [`division_codegen.rs`](../../crates/veln-backend-jvm/src/tests/division_codegen.rs)
  check that both layouts can write all classfiles and report the located
  failure when the required adapter filenames are near the filesystem limit.
- Host stack exhaustion with a waiting child task is checked for both run and
  reusable test entries in `crates/veln-backend-jvm/src/tests/concurrency.rs`.

- Cross-package function and handler selection through reachability, lowering,
  and JVM linkage, together with validation operand evaluation order, are
  checked in `crates/veln-backend-jvm/src/tests/basic_backend.rs`.
- Direct, anonymous-record, and composed runtime refinement success and
  declaration-order failure are checked by
  [`schema-runtime-refinement-validation`](../../examples/specification/run/schema-runtime-refinement-validation/).
  Focused command projections are checked in
  [`human`](../../examples/specification/run/schema-runtime-refinement-validation-human/)
  and
  [`JSON`](../../examples/specification/run/schema-runtime-refinement-validation-json/)
  forms. Imported public-alias resolution and terminal-declaration paths are
  checked by
  [`schema-runtime-refinement-validation-alias`](../../examples/specification/run/schema-runtime-refinement-validation-alias/).
- Format-neutral refinement encode behavior is checked by
  [`adt-variant-refinement-format-neutral-schema-encode`](../../examples/specification/run/adt-variant-refinement-format-neutral-schema-encode/)
  and
  [`adt-variant-refinement-format-neutral-schema-encode-json`](../../examples/specification/check/adt-variant-refinement-format-neutral-schema-encode-json/).
  Source-less refinement rejection is checked by
  [`adt-variant-refinement-format-neutral-schema-encode-source-boundary`](../../examples/specification/check/adt-variant-refinement-format-neutral-schema-encode-source-boundary/).
  Exact-companion access to a private refined schema is checked by
  [`companion-private-schema-access`](../../examples/specification/check/companion-private-schema-access/).
- Format-neutral typed pass-through decode behavior is checked by
  [`adt-variant-refinement-format-neutral-schema-decode`](../../examples/specification/run/adt-variant-refinement-format-neutral-schema-decode/)
  and
  [`adt-variant-refinement-format-neutral-schema-decode-json`](../../examples/specification/check/adt-variant-refinement-format-neutral-schema-decode-json/).
  Its public/private helper boundary is checked together with encode visibility
  by
  [`adt-variant-refinement-format-neutral-schema-encode-visibility`](../../examples/specification/check/adt-variant-refinement-format-neutral-schema-encode-visibility/).
  The positive capability-admission boundary is checked independently by
  [`adt-variant-refinement-decode-capable`](../../examples/specification/check/adt-variant-refinement-decode-capable/).
- Unsupported generated binary decoder capabilities, including singleton,
  union, and innermost nested selection, are checked in human and JSON form by
  [`adt-variant-refinement-decode-capability-human`](../../examples/specification/check/adt-variant-refinement-decode-capability-human/)
  and
  [`adt-variant-refinement-decode-capability-json`](../../examples/specification/check/adt-variant-refinement-decode-capability-json/).
- JVM networking execution evidence compiles checked programs with the
  exported standard modules. The backend cases exercise real socket and task
  cancellation through `net::IO` and `net::system()`. Separate Veln support
  checks nominal handler dispatch, creating-provider retention, host-operation
  order, option and byte forwarding, translated failures, retry state, and
  cleanup-failure unwinding without substituting fake behavior in production
  handlers.
- JVM atomic-state evidence checks bounded successor handoff, cancelled-waiter
  removal, queued callback failure, checkpoint cancellation, publication, and
  cell reuse in
  [`AtomicStateHarness.java`](../../crates/veln-backend-jvm/test-support/AtomicStateHarness.java).
- Normal completion, nested unwinding, registration-time snapshots, and the
  public test boundary are checked by
  [`deferred-cleanup-runtime-boundary`](../../examples/specification/run/deferred-cleanup-runtime-boundary/),
  [`deferred-cleanup-unwind-boundaries`](../../examples/specification/run/deferred-cleanup-unwind-boundaries/),
  and
  [`deferred-cleanup-runtime-boundary-json`](../../examples/specification/test/deferred-cleanup-runtime-boundary-json/).
- Human and JSON execution cases check cleanup-failure aggregation for a
  successful body in
  [`deferred-cleanup-success-cleanup-failure`](../../examples/specification/run/deferred-cleanup-success-cleanup-failure/)
  and
  [`deferred-cleanup-success-cleanup-failure-json`](../../examples/specification/run/deferred-cleanup-success-cleanup-failure-json/),
  and for an already-failing body in
  [`deferred-cleanup-failure-order-human`](../../examples/specification/run/deferred-cleanup-failure-order-human/)
  and
  [`deferred-cleanup-failure-order-json`](../../examples/specification/run/deferred-cleanup-failure-order-json/).
- The plain repeated join in
  [`http2-service-abrupt-shared-worker-control-json`](../../examples/specification/run/http2-service-abrupt-shared-worker-control-json/)
  runs without a service and reports the worker's failure and its cleanup note
  once. The enclosing `defer` in
  [`http2-service-abrupt-outer-defer-rejoin-json`](../../examples/specification/run/http2-service-abrupt-outer-defer-rejoin-json/)
  distinguishes a rejoin of the original worker after service cleanup from a
  join of a different worker whose failure has the same text.
- The ordinary defer rejoins in
  [`deferred-cleanup-rejoin-runtime-json`](../../examples/specification/run/deferred-cleanup-rejoin-runtime-json/)
  and
  [`deferred-cleanup-rejoin-contract-json`](../../examples/specification/run/deferred-cleanup-rejoin-contract-json/)
  check that separate unwinds can observe the same failure without reporting
  it twice, both for a propagated runtime failure and for a returned join error.
  The [`nested defer rejoin`](../../examples/specification/run/deferred-cleanup-rejoin-nested-order-json/)
  checks that a failure precedes a new note raised by a rejoin during its unwind.
- Cancellation ordering and related cleanup failures are checked by
  [`deferred-cleanup-task-cancellation`](../../examples/specification/run/deferred-cleanup-task-cancellation/),
  [`deferred-cleanup-task-cancellation-failure-human`](../../examples/specification/run/deferred-cleanup-task-cancellation-failure-human/),
  and
  [`deferred-cleanup-task-cancellation-failure-json`](../../examples/specification/run/deferred-cleanup-task-cancellation-failure-json/).
- Signed remainder in runtime contract predicates and its zero-divisor JSON
  failure paths are checked by
  [`contract-remainder`](../../examples/specification/run/contract-remainder/)
  for successful signed, endpoint, and large-divisor results,
  [`contract-remainder-failure`](../../examples/specification/run/contract-remainder-failure/)
  for a violated dynamic predicate,
  [`contract-remainder-mixed-failure`](../../examples/specification/run/contract-remainder-mixed-failure/)
  for integer division after a remainder, and
  [`contract-remainder-zero-json`](../../examples/specification/run/contract-remainder-zero-json/).

## Read When

- Use [http2.md](http2.md) for production HTTP/2 frame, HPACK, connection,
  header-list, and service behavior.
- Use the command-specific pages for CLI analysis, JSON records, and output
  envelopes.
- Use [examples.md](examples.md) to locate representative executable evidence.
- Use [source-decisions.md](source-decisions.md) only for rationale.

## Skip Unless Needed

- Do not use compatibility fixture adapter behavior as a production API
  guarantee.
- Do not use proposal pages or fixture manifests as current runtime rules.
