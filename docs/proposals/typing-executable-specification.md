---
role: proposal
update-when: The expression certificate check, executable typing model domain or typing divergence format changes.
---

# Executable typing specification

## Comparison boundary

Use [Types](../specification/types.md#compatibility-and-limits) as the
independent authority. Compare the compiler with the
[executable model](../specification/typing/README.md) on resolved terms, not
source text, name lookup, diagnostic text or spans. Derive rules from the prose,
not compiler code. If ambiguous prose requires consulting the implementation,
record the ambiguity beside the rule and seek a specification clarification.

The comparison must preserve the model's [term representations](../specification/typing/README.md#resolved-terms)
one-to-one, including owner identity. Use the [rule data contract](../specification/typing/README.md#rule-data-and-projection):
keep stable IDs on `rule(Id, Conclusion, Premises)`, treat a rename as deletion
and addition, and keep the relations pure and occurs-checked. Extend
`modeled_feature/1` and both positive and negative fixtures when expanding
the domain. Report unmodeled pairs separately; never count them as agreement.

## Extend local expression certificates

Extend the [expression checker](../specification/typing/README.md#local-expression-certificates)
to check [inference](../specification/types.md#inference-rules) against
[versioned module facts](../specification/typing/README.md#versioned-typing-facts).
For each new family derive the result from resolved inputs and child facts.
Check compatible and incompatible contexts, including corrupt observations.
Require independent evidence of the rejected judgement before reporting a
false rejection: a failed body can contain unrelated errors. Compare ground
types and admission rather than diagnostic codes.

Close each unmodeled expression category and each unsupported private signature
slot category. A category is closed when every observation in it is independently
checked, or the remaining observations have a counted exclusion reason. For
checked families, retain accepted and rejected fixtures and corrupt observations
that fail certificate validation. Keep all emitted nodes in the denominator;
classification as missing, unsupported or excluded is not a successful check.

Close a category outside the model only when its type depends on name resolution
itself, the specification still does not decide the judgement (link the
clarification PR), the observation is a recovery artifact with no specified
type, or an external declaration cannot be provided as an input fact. Missing
facts that can be provided and unimplemented rules are open work. Report the
count by category and reason, and report coverage and ledger changes with each
expansion. The [current coverage report](../specification/typing/README.md#rule-coverage)
uses the same distinction between missing inputs and rule gaps to route work.

## Shared inputs for certificate expansion

Use [checked project inputs](../specification/typing/README.md#observing-a-checked-function-body)
for remaining toolchain cases whose declarations are missing from standalone
observations. Keep unselected sources separate.

Extend the [standard provider state comparison](../specification/typing/README.md#standard-provider-state-allocations)
to updates whose result expectation supplies the result type because the
callback does not independently supply a `result` field, and to arity
refusals with independently checked operands.

Apply declaration-derived source ADT variance to certificate comparisons that
currently require equal nominal arguments. A supported covariant comparison
must accept a narrower payload or argument; reversing that comparison or
changing an invariant argument must not be accepted. Verify both directions in
fixtures and mutate the reported type or admission in a module certificate.
Expose missing declarations, binding inputs and resolved callable identities as
versioned boundary facts where available, including imported and prelude
declaration types, binders and effects. Do not emit inference worklists or
intermediate substitutions as typing inputs. A declaration identity must refer
to the selected owner, including when a local declaration shadows its spelling.

## Remaining expression families

Extend [local reads](../specification/typing/README.md#local-expression-certificates)
to residual arms on inferred roots, reads with different declared domains in
a transparent alias group, and catch-all bindings beyond a final arm on a
written whole parameter with independent preceding constructor coverage.
Extend refined field paths and nested matches on the same or unidentified
root when arm feasibility can be established without a recovered read type.
Extend completed monotypes at uses beyond standalone typed roots and direct
arguments to admitted standalone fixed calls. Extend completion witnesses beyond compared standalone fixed calls
and the [delayed vector contexts](../specification/typing/README.md#vector-elements).
Nested completing uses need evidence that the enclosing transaction retained
completion. Extend the verified two-contribution vector and dictionary case
to other peers, additional elements and nesting; do not infer the completing
type from the inferred function result. Unchanged reads include fresh
payload and record subpattern bindings when every active root is known.

Extend [selected qualified pattern projections](../specification/typing/README.md#pattern-bindings)
to cases with missing source templates and to independently admitted
selections in failed bodies. A recorded selection alone does not establish
the scrutinee's type after recovery.

Use the [observed-origin breakdown](../specification/typing/README.md#rule-coverage)
to separate external, standard-package, prelude and same-source callable gaps.
An observed origin does not establish admission.
Extend the [direct call comparison](../specification/typing/README.md#direct-calls)
to inferred callback results after recovery and retain the proper row in handler
construction arguments and enclosing call transactions. Extend [explicit argument refusal](../specification/typing/README.md#explicit-argument-refusal-without-an-instance)
to independently typed composite arguments and result obligations, without
using the recovered result as proof. Extend the [explicit generic value-arity
comparison](../specification/typing/README.md#explicit-generic-value-arity)
beyond compact ordinary type lists when the selected application supplies
independently resolved written arguments.
Extend [closed callback row comparison](../specification/typing/README.md#closed-callback-rows)
beyond positive callback parameters and declaration-independent empty bounds
to result-only substitutions and independently resolved nested bounds. The comparison now
includes [fixed nominal calls under selected handlers](../specification/typing/README.md#fixed-calls-inside-a-resolved-handler-body)
through the handled body, blocks and conditional branches. The corpus already supplies
project declarations for tracked standard-library sources, cross-module
explicit-call examples, selected implicit joint public inference examples,
selected cases with a manifest at the invoked package root, and the order
desk backend and distributed KVS application packages. Selected explicit-file
cases, including [network fixture cases](../specification/typing/README.md#versioned-typing-facts),
also supply shared context using the input lists in their own case manifests.
This includes the multiple-handler cleanup precedence and restoration tests,
the injected-effect worker isolation test, run cases with shared effect
fixtures, multi-file observability run cases, and single-file specification run cases
that import `std::http2`.
Extend shared observations beyond the covered cases, which now include
explicit import-alias checks, channel stream and socket adapter effect checks,
the consumer checks for dependency source variance, and same-root checks
of only `main.veln` with explicit `std` imports, to other independently
identified toolchain and example projects without increasing the counted
sources or expressions. For [published
module values](../specification/typing/README.md#published-module-value-reads),
extend declaration-typed body reads to independently derived module-root
refinements. Extend selected collection query checks to missing or incompatible operands and dictionary
queries. Extend [fixed nominal invocation rows](../specification/typing/README.md#direct-calls)
from unmasked committed arguments to masked arguments with independently
established scope. Cover inferred effects and separately justified additions
to written rows. Cover
open rows when facts identify their owners and binders. Keep calls without an identified declaration distinct from
checked direct calls. Extend [selected scheme alias comparisons](../specification/typing/README.md#resolved-targets)
to nested lexical bindings and refusals beyond ordinary value arity,
including omitted joint calls, when independent inputs are available. For transparent scheme
initializers, extend the selected source alias comparison to nested scopes
when the facts establish the lexical binding order there. In failed bodies,
keep declaration-spelled initializers without a separate source selection
unmodeled until a selection fact distinguishes them from recovered names. For explicit ordinary arguments
beyond the compact built-in syntax, observe the resolved written list before
using any resulting instance. Extend this comparison to enclosing rigid
arguments and nominal labels only when their identity and scope can be checked.
Extend the [fixed stdio](../specification/typing/README.md#fixed-stdio-invocations),
[time](../specification/typing/README.md#fixed-time-invocations),
[process](../specification/typing/README.md#fixed-process-invocations), and
[string concatenation](../specification/typing/README.md#fixed-string-concatenation)
invocation comparisons with other documented signatures. Extend fallback
[prelude helper checks](../specification/typing/README.md#contextual-prelude-helpers)
to source-level witnesses of refusal. Distinguish prelude byte identities from
source declarations when the current opaque resolved token is shared. Extend the
[channel construction and receive comparisons](../specification/typing/README.md#channel-construction-and-receive-invocations)
and [send comparisons](../specification/typing/README.md#channel-send-invocations)
to other dependent concurrency signatures only when an independent item
witness is available. For [sender endpoint calls](../specification/typing/README.md#channel-sender-endpoint-invocations),
extend comparison to calls that lack a complete sender operand but still
have independent refusal evidence. Extend [receiver-list selection](../specification/typing/README.md#channel-receiver-list-selection-invocations)
to conflicting result expectations, implicit pipeline operands and incomplete
receiver lists when those contexts supply an independent item. Extend the
[receiver-pair comparison](../specification/typing/README.md#channel-receiver-pair-selection-invocations)
to right operands with differing items when their assignment relation is
independently modeled, and to separately justified result or pipeline contexts. [Task join](../specification/typing/README.md#task-join-invocations)
and [cancellation](../specification/typing/README.md#task-cancellation-invocations)
derive their parameters from a complete task operand. Extend cancellation to
missing task operands only when independent refusal evidence is available.
Extend [task creation](../specification/typing/README.md#task-creation-invocations)
beyond complete jobs with closed builtin rows and compact written type
arguments. Compare noncompact written arguments once the selected application
retains independently validated types, and omitted applications whose result
context supplies an independent item. Compare nominal and open job rows
only after their effect and binder identities and enclosing masks are available.
Explicit channel construction compares one
validated closed caller annotation. Conflicting complete item contexts,
open annotations and recovery-only capacities still need separate inputs.

Extend [inferred payload constructors](../specification/typing/README.md#inferred-payload-constructors)
to incomplete, nested and multiply constrained instances when independent
payload witnesses are available. Complete matching base and refined contexts
already work from the resolved constructor, including module aliases. Do not
take type arguments from the observed result.

For [selected nullary constructors](../specification/typing/README.md#selected-nullary-constructors),
report unresolved names separately from missing source descriptors and
incomplete argument contexts. Compare imported descriptors when available.
[Selected source-less nominal constructors with closed monomorphic payloads](../specification/typing/README.md#inferred-payload-constructors)
now use their own declarations. [Selected compiler-provided generic constructors](../specification/typing/README.md#contextual-compiler-provided-nominal-constructors)
already compare a complete matching expectation. Extend to missing or partial
expectations only when independent inputs fix the type arguments. Extend the
[selected prelude alias comparison](../specification/typing/README.md#inferred-payload-constructors)
beyond closed nongeneric payload declarations at the selected exposure.

Extend [nested annotation refusal](../specification/typing/README.md#refusal-in-an-argument-block)
beyond a flat compiler-owned type argument list to independently resolvable
nominal annotations and initializer incompatibility.

Other remaining families include generic applications with written arguments outside the closed immutable fragment or no committed instance beyond [recovered primitive contexts](../specification/typing/README.md#recovered-parameter-context)
and [direct operator and lookup refusals in a non-tail argument-block line](../specification/typing/README.md#refusal-in-an-argument-block),
residual and nested refined field paths beyond a single anchored catch-all, and module-root field paths, inferred vector and dictionary joins beyond same-base builtin and local source variant unions,
empty vector completion after refused invocations beyond [certified argument-block refusal with a written subsequent context](../specification/typing/README.md#vector-elements),
function value selections with unavailable declaration types or provisional effects, nested monomorphic references in failed bodies when context can be separated from a rejected enclosing invocation, generic source constructors with partial or inferred arguments and payloads requiring source variance, propagation with an incomplete operand or independent recovery evidence still missing, inferred branch joins beyond same-base builtin and local source variant unions, contextual branches beyond the scoped assignment domain or in failed bodies without independent admission evidence, and remaining imported source pattern projections.
Keep unobserved and unsupported cases visible, including handlers, schema operations without resolved eligible shapes or with
operands outside the comparison domain, recovery and unresolved external definitions.

### Remaining operator comparisons

Extend the [numeric operand context comparison](../specification/typing/README.md#operator-results)
beyond independently fixed literal or monomorphic result shapes and their
structural composition. In particular, peers that depend on explicit generic
substitution, propagation or source-order local completion still need
independent inputs. Do not use an observed inferred instance as a witness for
its own constraint.

Check remaining pipeline invocations outside the direct call domain. Retain the [operator refusal evidence boundary](../specification/typing/README.md#operator-results)
when extending to operands whose type is missing. Keep missing body or
operand observations separate from independently diagnosed refusals. The
[current divisor check](../specification/typing/README.md#constant-integer-divisors)
already follows written callable fields bound to locals and resolved pipelines
with a fixed written result. For a refused ordinary generic call, extend the
comparison to its fixed written result, distinct from a result that depends
on tentative type arguments. Follow that fixed result through a block tail,
branch, field read, or compatible constructor pattern, including when every
branch arm is refused and there is no reported `Int` result at the selected
path. Compare the diagnostic when a local invokes a fixed callable selected
by a field read or record pattern after such a join. Also check a fixed
callable payload saved in a record field and invoked through a local alias.
In project facts, require independent evidence of the resolved owner of a
qualified constructor head. Keep an unknown owner distinct from a proven
incompatibility, even when the qualifier spells a known type name.
Extend the comparison to success projections as well. For `?`, compare an
independently written `Result` success type and fixed result evidence carried
by a compiler `Ok` payload. Neither a contextual success type on `Err` nor
a same-named constructor from another ADT supplies that evidence. Check that
saving the `Err` in an unannotated local or alias does not turn that contextual
type into independent evidence at a branch join.
Use the [current specification's checked examples](../specification/types.md#constant-integer-divisor-admission)
to distinguish these cases in the comparison. Compare the divisor observation
independently of any propagation error or admission of the expression that
uses the refused operator.
Extend the comparison of omitted private returns beyond the
[bounded match prerequisites](../specification/typing/README.md#private-match-results),
including scrutinees whose evaluation depends on ordinary calls.
For ordinary generic calls, distinguish recovery types from independently
supported bounds. Include an independent block tail and a clean record field
beside a refused field in the same argument. Neither an independent bound nor
a recovered type certifies admission of the whole argument.
Extend the [fixed-call comparison](../specification/typing/README.md#direct-calls)
to general reads of refused initializers, beyond the supported
[annotated local callable initialized by a fixed source call](../specification/typing/README.md#constant-integer-divisors).
In a block or branch argument, derive evaluation refusal separately from any
independent selected type. Apply the same distinction to a schema operand
before using the helper's result as evidence of an omitted return.

### Remaining generated schema calls

Use the [schema gap reasons](../specification/typing/README.md#schema-operation-certificates)
to check incomplete observation contexts against each case's declaration
inputs, including remaining nested and dependency package sources. Retain gaps for
selected declarations without eligible helpers until eligibility can be
compared independently or a scope boundary is established.

## Nominal effect operations

Extend the [nominal operation certificate](../specification/typing/README.md#effect-operation-calls)
beyond resolved handled bodies (including evaluated paths through `match`),
direct construction arguments and accepted arguments of selected ordinary calls outside a handler
(including immediate accepted operation arguments under `defer`). Cover remaining
argument expressions and enclosing transactions only when their surrounding
effect judgment supplies an independent context. Use the [operation selection reasons](../specification/typing/README.md#effect-operation-calls)
to distinguish lookup failures in the loaded context from missing selection facts.
Determine which formatter-only sources lack a typing command that selects the
operation's fixture and which remaining inputs can still provide a checked project
or selected operation. Extend [ordered handler applications](../specification/typing/README.md#ordered-handler-applications)
to richer construction expressions beyond literals, fixed calls, admitted operations,
supported integer expressions, written parameter reads, and selected nongeneric
nullary source variants. For nested applications, cover enclosing contexts
beyond resolved handled bodies and accepted ordinary arguments only when
an independent retained-row judgment is available.
Beyond bounded sequential blocks and explicit
two-way conditionals, written parameter reads and simple local reads from
independently verified earlier block initializers, cover reads of
preceding unannotated function-body roots beyond literals, selected nullary
source variants and ordinary nullary calls with written results. Cover wider
branch forms and other scope-dependent reads with independently derived rows.
[Resolved operation clauses](../specification/typing/README.md#observing-a-checked-function-body)
provide observed expression trees, context and operation argument keys, and an
independent result obligation. Check retained clause effects against their
declaration. Handler execution and
clause dispatch are not inputs to these comparisons.

## Recovery and holes

Extend the [hole context certificate](../specification/typing/README.md#hole-context-and-recovery)
to generic and indirect call arguments, richer written types, and validated
contexts in failed bodies. For unconstrained conditional results, extend the
comparison beyond discarded results and simple unannotated function-body
bindings with no reads, and beyond a single independently derived primitive
or nullary variant prefix. Classify ordinary expressions without a
synthesized type by evidence of checking or recovery. For empty vector
initializers whose first read is [inside a refused argument](../specification/typing/README.md#vector-elements),
prove whether the refused argument discarded a tentative completion and how
a later committed consumer completed the binding. Separately, extend the [first written context certificate](../specification/typing/README.md#vector-elements)
to parameters that depend on inferred ordinary arguments, nested calls,
and conditionals whose type comes through a non-conditional expression such as a record field or constructor
payload. For delayed records of empty vectors, the comparison covers the first
read at an independently checked format-neutral encode bound to an unannotated
local. Extend it to mixed initializers and other independently established
consumers. A failed function by itself does not establish recovery. [Diagnosed unresolved and ambiguous uses](../specification/typing/README.md#hole-context-and-recovery)
are reported separately from absent declaration facts, including propagation
blocked at its direct call operand. Other propagation failures without a
synthesized type still need independent evidence outside the
[direct unhinted literal refusal](../specification/typing/README.md#postfix-projection). Extend the
[module initializer fragment](../specification/typing/README.md#observing-a-checked-function-body)
to selected constructors. Published value references already use the finalized
publication environment. When a dependency is unavailable, report the lack of
an independent initializer type without treating recovery as a passing check.

## Remaining private evidence

Extend [scalar transport](../specification/typing/README.md#private-scalar-evidence)
to check independent argument provenance beyond closed identity calls. Account for
explicit argument resolution beyond [committed explicit scalars](../specification/typing/README.md#committed-explicit-scalar-producers) and the [uncommitted scalar check](../specification/typing/README.md#uncommitted-scalar-producers), selected generic values beyond closed unit sinks, caller expectations beyond closed tail chains and fixed scalar callback inputs,
composite slots beyond direct callable result chains, independently witnessed
collection tails (including [bounded nesting and empty members](../specification/typing/README.md#private-collection-results) and [contributed vector bounds](../specification/typing/README.md#private-vector-contributed-bounds)), [checked `if` branches with at most one simple initializer](../specification/typing/README.md#private-conditional-results), and [selected constructor tails with complete independent payloads, including the direct and vector positions of a single binder](../specification/typing/README.md#private-constructor-results). Extend constructor and contextual collection members beyond single blocked
aggregates and propagation without a contextual builtin constructor. Extend
private scalar flow to compare how nested deferred binding scopes constrain
omitted signatures. The [current divisor certificate](../specification/typing/README.md#constant-integer-divisors)
already uses defer layouts to check constructor-pattern visibility. The
[current private scalar comparison](../specification/typing/README.md#private-scalar-evidence)
can compare an independent tail but leaves a provisional recursive return
unsupported across deferred evaluation. Verify whether that evaluation
preserves or withdraws the candidate, including when a local or selected
field carries the dependent block result and when selection instead yields
an independent result. Distinguish an unsupported path from proof that a
rejected value cannot publish a type even when no independent caller exists. Include reordered programs, distinguishing
rules and fixtures, and mutated facts for each family.
