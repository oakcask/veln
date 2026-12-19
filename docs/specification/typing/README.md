---
role: specification
authority: normative
specification-coverage: usage=#running-the-check; behavior=#assignment-rules; limits=#scope-and-failures
update-when: The executable typing rules, resolved term shapes, rule IDs, fixture outcomes, versioned compiler observations, certificate or generated comparison scope, projection format, verification commands, or typing-check time limits change.
---

# Executable typing model

The model checks selected [type relations](../types.md#compatibility-and-limits),
effect rows and expression judgements independently of the compiler. The prose defines Veln behavior. The rules and
fixtures test that reading of the prose; the Markdown view is a projection of
the rules, not independent evidence.

## Running the check

With Rust and SWI-Prolog installed, run the fixture and compiler-comparison
checks from the repository root. The first command checks the fixtures, tests
the projection, and prints the rule view. The second compares compiler
decisions using the same Cargo profile as `test--typing-specification`:

```sh
node workflow-scripts/check-typing-executable.mjs
cargo run --locked --profile test -p veln-repo-typing-oracle
```

For a single operation use:

```sh
swipl -q -s docs/specification/typing/typing-executable.pl -- --check
swipl -q -s docs/specification/typing/typing-executable.pl -- --rules
```

Put one or more ground `assignable(Actual, Expected).` terms in a file under
`typing-fixtures/assignable/`, as in the [widening fixture](typing-fixtures/assignable/accepted/widening.pl).
The subdirectory names the expected outcome. Each group has a separate count. A mismatch fails
the check and reports the file, line, input and both outcomes.

## Mechanized core

Use the Lean release pinned in `lean-toolchain` and SWI-Prolog. From
`docs/specification/typing/proofs`, run each comparison with pipeline
failure propagation enabled:

```bash
set -o pipefail
lean -j1 -s8192 -DwarningAsError=true --run Rows.lean | swipl -q --on-error=halt -f none -s compare.pl -- rows
lean -j1 -s8192 -DwarningAsError=true --run Types.lean | swipl -q --on-error=halt -f none -s compare.pl -- types
lean -j1 -s8192 -DwarningAsError=true --run Admission.lean | swipl -q --on-error=halt -f none -s compare.pl -- admission
lean -j1 -s8192 -DwarningAsError=true --run Safety.lean | swipl -q --on-error=halt -f none -s compare.pl -- safety
```

[Rows](proofs/Rows.lean) proves inclusion reflexive and transitive, composition
associative, and substitution of a fixed row for one formal monotone in the
input. A composed row is included in an upper row exactly when each operand
is included, and composition is monotone in both operands. These proofs apply
to arbitrary lists of atoms with decidable equality, not just the two nominal
labels and two binder identities in the sample. Composition concatenates
lists; membership ignores order and repetition. `solve_least` proves that
an accepted solution is within its upper bound, that the invocation row
combines the fixed effects with that solution, and that any candidate covers
both lower requirements with the fixed effects exactly when it contains the
solution. `solve_exists` proves that a solution exists exactly when the fixed
row together with the upper bound covers both requirements. The theorem
assumes two already-derived lower rows and one upper row; it does not prove
correct extraction of bounds from a Veln signature.

[Types](proofs/Types.lean) represents the [bounded comparison](#bounded-comparison)
by a shape key and four arbitrary-width masks. The key distinguishes nominal
identity, `Option` depth and callable shape. Each shape in this domain has at
most one positive, negative, fixed and unused argument. Assignment compares
positive masks by inclusion, negative masks in reverse and fixed arguments
by identity. Unused arguments affect exact identity and bound admission but
not assignment. `fields` proves the required direction at every occurrence
for arbitrary lists of input nesting depths, including mixed polarities.

For these representations assignment is a preorder. Join takes the union
of positive masks and a contributed lower bound of negative masks. Meet
selects a contributed type. Both are commutative, idempotent, bound both
inputs and associate when both inner bounds exist. These are partial laws,
not a total lattice. The comparison checks every ordered pair and variance
class, not arbitrary Veln shapes with multiple arguments of the same polarity.

[Admission](proofs/Admission.lean) defines the [scalar evidence](#private-scalar-evidence)
closure over fixed seeds and a list of directed edges. One step is monotone
in known evidence. Inductive reachability is the least fixed point; any
sound saturated result equals it, and permuting edges preserves it. Every
derivation retains the status and scalar of an original seed. In particular,
rejected and recovery seeds alone cannot produce a constraint, even through
cycles. This assumes a fixed graph, not correct seed extraction or fair
scheduling. The comparison checks whole-value admission and each transport
step on all primitive types and statuses, with sample field and payload
paths including nested selection and the eight-step limit.

[Safety](proofs/Safety.lean) proves progress and one-step preservation for
closed expressions built from primitive literals and pure conditionals.
Following [conditional execution](../execution.md#runtime-readiness-and-host-boundaries),
reduce the guard first and then select only the indicated arm. An `else if`
nests in the false arm; a missing `else` contributes unit. Only Boolean
payloads matter in this fragment. A well-typed expression is a value or can
step, and any step retains its type. The comparison exercises every primitive
literal type and every triple of primitive guard and arm types. Neither the
proof nor this comparison covers bindings, calls, effects, cleanup or backend
execution.

The separate `test--typing-proofs` workflow checks the proofs without
Mathlib. The [comparison](proofs/compare.pl) requires exactly the Prolog
comparison keys and results, without compiler divergence exceptions. It
also checks residual inference and result-only calls on the finite sample;
those checks are not proofs for arbitrary calls. Neither finite agreement nor
the theorems establish compiler equivalence or runtime safety.

## Rule coverage

After building the oracle, export the corpus before running the coverage
check, as in CI. This keeps compiler export time outside the Prolog check's
45-second limit.

```sh
(
  set -e
  facts=$(mktemp)
  trap 'rm -f "$facts"' EXIT
  target/debug/veln-repo-typing-oracle --corpus > "$facts"
  swipl -q --on-error=halt -f none -s docs/specification/typing/typing-executable.pl -t halt -- --coverage < "$facts"
)
```

This checks the fixtures and the [expression certificates](#local-expression-certificates)
against the same rules. The [report](typing-coverage.pl) counts distinct IDs
in completed proof trees, including nested premises, and lists the remaining
IDs in sorted order. The denominator is every projected rule. Repeated proofs
count once. A premise explored only in an abandoned derivation does not count.
A check that stops at the first proof need not exercise other applicable rules.

The typing workflow retains the same Markdown summary as a
`typing-coverage-<revision>` artifact. When comparing two revisions, inspect
both denominators, the missing IDs and the unsupported expression categories:
a changed corpus or a new rule can lower a percentage without losing checks.
The typing workflow also exports the same corpus in a second process and
compares the two streams byte for byte. This checks export order and IDs
independently of the coverage counts. The seven-minute CI job limit covers
the cold build, checks, and both exports. The coverage step has its own
shorter bound.

The expression report counts every unmodeled node by status, expression kind
and reason. `facts` indicates a missing boundary observation, such as the
resolved declaration for an invocation; `rules` indicates a certificate gap,
such as an application without a committed generic instance. A missing
observation does not establish that it can never be supplied. Neither class
is an exclusion from the comparison scope or a successful check. Unsupported
private signature slots appear separately: an absent independent evidence
witness does not prove that a value was refused.

A second table subdivides unsupported names, calls and explicit applications
by role and observed origin, without adding to the totals. A standalone name
or application is a value; its use as a callee is a target. Calls are
invocations. The origin comes from selection and declaration facts, not from
the spelling: for example, a same-spelled source function is not a prelude
helper, and a selected external definition can lack an invocation decision.
`external_source` denotes a non-standard function declared in another source;
standard-package declarations and prelude selections have separate counts.
An identity with no signature and an unobserved selection are distinct.

This measures execution, not the number of accepted expressions. It includes
auxiliary goals and finite lookup table construction, even when the subsequent
expression is unsupported. It excludes separate compiler comparisons, property
checks and unit tests. A missing ID is a prompt to inspect fixtures and rule
ordering, not a rejected program or an equivalence result.

### Prose coverage

The typing workflow checks the rule IDs in links from [Types](../types.md)
and [Effects](../effects.md) against the generated headings. Include IDs as
inline code in the link label and point to the corresponding explanation in
this document. A link covers only the named judgment, not its entire section.
Use the ID to find the exact heading in the generated rule view. Each level-two
or level-three section without such a link needs a reason below. Remove the
entry when adding a link. Examples and references are included so that the
check need not infer which headings are normative.

| Page | Section without a rule link | Reason |
| --- | --- | --- |
| types | Representative usage | The example combines multiple judgments, not a separate rule. |
| types | Ordinary-only selection and pending results | No pending inference state is exported. |
| types | Nested inference work | Work accounting is not a typing judgment. |
| types | Executable integer evaluation | The model evaluates the integer subset for divisor admission, not general runtime execution. |
| types | Closed scalar expression folding | The model does not compare optimizer or lowering behavior. |
| types | Schema predicate operators | The model does not evaluate schema predicates. |
| types | References | Evidence routes are not judgments. |
| effects | Representative usage | The example combines effect operations and execution. |
| effects | Refused effect arguments | The ordered handler application certificate covers supported divisor refusals through an independent tail or branch; the operation certificate does not. |
| effects | Scoped host adapters | Handler execution is not modeled. |
| effects | Limits | Runtime effect boundaries require more than label comparisons. |
| effects | References | Evidence routes are not judgments. |

## Assignment rules

The [finite assignment sample](type-terms.pl) starts with `int`, `string`,
`unit`, `adt(owner(demo, states), 'State', [])`, its `'Ready'` and `'Closed'`
singletons and compiler-owned `adt(builtin, 'Option', [T])` over any modeled
`T`. The second finite ADT `Signal` has `Amber`, `Green` and `Red` in the
same module. Use singleton terms for one variant, a sorted `finite_set` for
two and the base for all three.

The standalone assignment fixtures and finite comparison enumerate this
sample and the source-variance and pure-function cases below. This domain is
not the full domain of the `assignable` relation. Expression certificates
admit other shapes by judgement and can use assignment on `Bool`, `Float`,
and complete records, for example when checking record fields and
constructor payloads. An
[outside-domain assignment fixture](typing-fixtures/assignable/unmodeled/outside-domain.pl)
is unmodeled in the standalone comparison, not rejected by Veln.

| Rule ID | When assignment succeeds |
| --- | --- |
| `assign_refl` | The types are identical. |
| `assign_state_widen` | A singleton widens to its resolved base, including either singleton of the sample `State`. |
| `assign_option` | Both types are compiler-owned options and the actual argument is assignable to the expected argument. |
| `assign_signal_subset` | Every actual variant belongs to the expected set. |

For example, `Option<State::Ready>` is assignable to `Option<State>` by
`assign_option` with premise `assign_state_widen`. Reversing the assignment
fails. No rule admits the base where a singleton is required.

### Source variance

The five unary source declarations in `demo::states` take `State` or either
singleton in the comparison. `source_variance` folds positive and negative
occurrences across all payloads. `Producer` stores the argument, `Consumer`
uses it in a function input and `Twice` nests that input twice. `Fixed` uses
both polarities across two variants and `Ignored` has no occurrence.
`assign_source` uses forward, reverse, exact or unrestricted comparison for
covariant, contravariant, invariant or irrelevant parameters respectively.
`exact_resolved` requires identical resolved terms even if assignment succeeds
in both directions. `join_source` joins positive arguments and meets negative
ones. Invariant and irrelevant arguments must match exactly for either bound.
The [fixtures](typing-fixtures/assignable/rejected/variance.pl) distinguish
failed admission from ordinary assignment. To test a mixed occurrence
without taking `assign_refl`, ask `variance('Fixed',invariant)` and
`compare_arg(invariant,A,B)` separately. Identical `Ready` arguments
[pass both checks](typing-fixtures/assignable/accepted/variance.pl),
whereas changing just one to `State` fails the second check, in either
order. An unknown declaration or unsupported operand is unmodeled.

For direct call certificates, [the source-local pass](source-variance.pl)
starts each parameter at irrelevant and composes payload positions to a
least fixed point. Function inputs reverse position, including the rest
input, and every variant contributes. A missing composed declaration with
arguments blocks the classification of its dependents. `assign_resolved_source`
compares the arguments using those classifications. `source_tag_base`,
`source_set_base`, `source_tag_tag`, `source_tag_set` and `source_set_set`
add tag containment without weakening the argument comparison. The
[assignment fixtures](typing-fixtures/assignable/accepted/source-variance.pl)
exercise this on refined inputs independently of compiler observations.

### Pure functions

`assign_function` compares fixed inputs in reverse order of assignment
(not argument position), requires equal arity and variadic presence, compares
variadic elements in the same reversed direction, and compares results
forwards. `join_function` meets each input and joins the results. A missing
input meet rules out a structural join. The [shape fixtures](typing-fixtures/assignable/rejected/functions.pl)
distinguish a variadic element from a single fixed argument. The function
sample has empty rows and uses `State` and its two singletons for each
position. Effects and nested functions are outside this sample.

### Bounded comparison

For `join(A,B,C)` and `meet(A,B,C)` fixtures under `typing-fixtures/bounds/`,
acceptance means that `C` is the selected bound. `join_finite` takes the union
of variant masks, `join_option` joins arguments recursively and `join_refl`
keeps identical inputs. `meet_left` and `meet_right` select a contributed type
assignable to both inputs. Two incomparable sets have no contributed meet,
even when they overlap. See the [negative fixtures](typing-fixtures/bounds/rejected/finite.pl).
The finite comparison does not model structural joins of records with
identical labels or function joins that union concrete effect rows. Those
are current [language rules](../types.md#bounded-joins-and-meets), not
restrictions implied by an absent derivation in this sample. Expression
fixtures for contributed record candidates do not cover synthesis of a new
record shape.

For example, the join of `Producer<Ready>` and `Producer<State>` selects
`Producer<State>`. Changing both constructors to `Consumer` instead selects
`Consumer<Ready>` because the argument position reverses. The
[opposite choices](typing-fixtures/bounds/rejected/variance.pl) fail.
A [function join](typing-fixtures/bounds/accepted/functions.pl) can take
its fixed input from one contribution and its variadic element from the
other. It need not equal either original function.

The [comparison](typing-comparison.pl) checks exact identity, assignment, join and meet
for every ordered pair of 61 types: the three primitives, `State` and its two
singletons under zero to two `Option` layers, the seven nonempty `Signal` subsets,
the 15 source instances above and 21 pure functions (no input, one fixed
input or one variadic element). It also compares the five classifications
and checks assignment direction against the underlying argument relations. A bound result is `some(Type)` or `none`. The model checks idempotence,
commutativity and the direction of each bound. It checks associativity when
both intermediate bounds exist; absence is not a bottom type. For each pair the compiler supplies its decision, not a
model premise. The model independently enumerates the expected inputs and
checks reflexivity and transitivity on its own answers. Missing, duplicate,
extra or unmodeled comparisons fail the check.

Record exceptions as ground terms in [known-divergences.pl](known-divergences.pl):
`divergence(Input, Model, Compiler, Class, Reason, Tracking).` Use the resolved
judgement, its two different decisions, `model`, `compiler` or `ambiguous`,
a nonblank reason atom and the quoted URL of the Veln pull request correcting
the discrepancy or clarifying the specification. A new or changed discrepancy,
duplicate input or stale entry fails the check. Remove the entry as soon as
the decisions agree. A compiler correction also needs a regression test at
the affected compiler boundary.

### Effect rows

For the [effect-label rules](../effects.md#effect-labels), `row_bits` distinguishes
`left::io::Log` from `right::io::Log` and distinguishes the caller's rigid
`E` from the callee's `E`. These are resolved identities, not aliases. Each of
four concrete prefixes can have no tail or one of those two tails.
`row_inclusion` requires every entry of the first row in the second.
`row_compose` unions caller effects. `substitute_bound` replaces only the
callee tail and retains the concrete prefix. `substitute_closed` preserves a
row without that tail, including an enclosing rigid tail.

`call_row` checks two callbacks of type `fn(T) -> String` after fixing `T` to
`Int`. Both expected callbacks share a prefix and a call-bound tail. The least
solution is the union of their actual effects minus that prefix. A callback
under a consumer input supplies an upper bound for the tail alone. A solution
outside that bound rejects the call without publishing a row. On success
`checked(S,I)` reports the selected row and the instantiated result callback's
effects, which must also equal the invocation effects in this sample.
`result_row` covers a separate declaration with no arguments and a tail only
in its returned callback: `S` is empty and `I` retains the prefix.

The [row comparison](row-comparison.pl) checks 144 inclusions, 64 compositions,
96 substitutions, 2,048 constrained calls and four result-only calls. It checks
reflexivity and transitivity of inclusion, associativity of composition and
preservation of inclusion under one substitution. The [fixtures](typing-fixtures/rows/accepted/rows.pl)
use `includes_row(Subset,Superset)` and `solve_row(Prefix,A,B,Upper,S,I)`.
The checks do not resolve imports, infer omitted ordinary arguments or run handlers.

### Resolved terms

The model consumes resolved identities, not spellings, aliases or source text.
An owner is `builtin` or `owner(Package, Module)`. A resolved core reference
`ref(Owner, Definition)` identifies the definition within its owner. Names and
identity components are atoms. The [term vocabulary](type-terms.pl) also
recognizes shapes outside the assignment domain:

| Representation | Meaning |
| --- | --- |
| `int`, `string`, `unit`, `bool`, `float` | Primitive types |
| `adt(Owner, Name, Args)` | Nominal constructor with ordered type arguments |
| `singleton(Base, Variant)`, `finite_set(Base, Variants)` | One or at least two variants of a resolved ADT |
| `record([Field-Type, ...])` | Fields keyed by name |
| `rigid(Binder, Name)` | Type variable owned by a definition reference |
| `fn(Params, Variadic, Return, row(Labels, Variables))` | Ordered fixed parameters, `none` or `some(Type)` for the variadic element, a result and an effect row |

In certificate terms, `Path` uses `builtin`, including in the result of
`process::cwd`. Other fixed host types use the opaque identities exported by
the compiler, for example `adt(owner(resolved,'Task'),'Task',[T])`. The provider
cell uses the qualified identity `std::io_provider::State` because its
specialization checks the selected standard source declaration. These terms
are wire identities, not interchangeable spelling conventions; a matching
display name alone is not evidence of a matching declaration.

Labels are definition references. Row variables are `effect_var(Binder, Name)`
with a definition reference as binder. Field names, variant sets, label sets
and variable sets are strictly increasing in Prolog standard term order. Shape
checking does not resolve declarations or verify their arity or membership.

### Rule data and projection

Each [rule](type-relations.pl) is `rule(Id, Conclusion, Premises).` with a
unique stable ID matching `[a-z][a-z0-9_]*`. A rename removes an ID and adds
a new one. The conclusion and each element of the premise list must be
judgements from the exporter’s closed vocabulary. Variables are shared within one rule application and
fresh at the next. The [model](typing-model.pl) unifies with an occurs check
and records `proof(Id, Children)` in premise order. An empty list needs no
further proof.

The [exporter](typing-rules-export.pl) reads the same data without loading it
as code. It prints all rules in source order with stable variable names,
premises above a horizontal line and the conclusion below. Rule files admit
no directives, expansion hooks, executable bodies or other goals such as cut,
negation, `is/2` or assertion. Keep decisions about failure and resource limits
outside the relation.

## Scope and failures

- `accepted` means a derivation exists. `rejected` means an in-domain pair
  has no derivation. `unmodeled` means at least one operand is outside the
  declared features, even if both operands are identical.
- An invalid input shape, empty fixture group or file, invalid rule source,
  exhausted proof search depth or timeout fails the check, not the judgement.
  The executable limits `--certificates` and `--coverage` to 45 seconds and
  other commands to ten seconds. CI gives the Prolog coverage step a
  50-second outer limit and the whole typing specification job seven minutes,
  including the cold build and both corpus exports. The depth limit for
  `outcome/3` is 512.
- The comparison does not resolve names, infer whole function bodies, or
  check human or JSON diagnostic rendering. Some certificates check specific
  refusal observations. Passing fixtures and comparisons show finite
  agreement, not equivalence to the implementation or a proof for all inputs.

## Observing a checked function body

The `typing-oracle` feature exposes `observations::observe` to repository
checks, not to the Veln CLI. Pass a lowered surface module; results follow
function declaration order. Each body uses its own checker and the module's
final signature environment. `failed` reports body errors, not the validity
of the entire project. The normal checker and lowering never consume these
observations.

Look up expected and synthesized types by expression ID. Only ground types
cross this boundary. A completed expression supersedes its initial type.
An absent type means no ground observation, not successful checking. A
missing expression (for example a callee resolved directly as a declaration)
is not a missing AST node. Direct effects are the retained uses at each node,
not a reconstructed transitive effect row. Parameter, result and declared or
inferred effect information comes from the resolved function signature.

For local value reads with a declaration key, `local_references` maps the
expression ID to that module-local declaration key. Compare it with the
parameter or binding pattern's node ID displayed with `param` or `pattern`,
not with the spelling of the name. A [deferred read](../name-resolution.md#value-calls-and-shadowing)
continues to identify the captured declaration after legal replacement. An
unresolved name has no local entry. Absence does not prove an unresolved name:
nonlocal references and directly resolved call targets need not pass through
local value lookup. This map does not certify the type or admission of a use.

For ordinary calls reaching argument admission, `decisions` is keyed by call
ID. The `target` symbol alone does not identify a declaration. When the
call origin identifies a function in the observed source, `declaration`
retains its node ID whether or not the call is admitted. Both the node ID and
declaration span must match. A source-less generic prelude scheme belongs
to another syntax tree. Matching the selected declaration ID and span against
that scheme yields `Prelude`, not a local ID or a match by spelling. Argument
evidence and committed instances are independent of this check. A call
through a local function value
has no declaration ID, even when its spelling matches a declared function.
For a monomorphic local callable, `local_targets` maps the callee expression
ID to its binding key. This is the same key as for a read, not an entry in
`local_references`. The mapping records selection before argument checking,
including a callable retained for recovery. It does not certify invocation.
Do not substitute the callee expression's ID or look up a declaration by
name in that case. To check direct and shadowed calls, run
`bash scripts/agent-test -p veln-sema --features typing-oracle --lib typing_oracle::observations::tests`.

`accepted` argument evidence means that the argument supplied a ground
value without failed provenance. It can still have the wrong parameter type.
`rejected` means the ground value had invalid provenance and `recovery` means
the checker lacked a ground value. Local admission also checks arity and
compatibility. A missing decision (including an earlier resolution failure)
must not be read as success or rejection. The separate `instances` map, keyed
by callee ID, contains **only committed** generic and row calls. A rejected
parent can discard a locally admitted child's instance. Only this map supplies
ordinary arguments and effect substitutions, never a trial solution.

## Versioned typing facts

After building the repository tool, pipe a single UTF-8 module to
`target/debug/veln-repo-typing-oracle --facts`. For all tracked inputs, use
[the certificate command](#local-expression-certificates), which validates
the stream while checking nodes. To test the reader and round trip separately,
run from the repository root:

```sh
swipl -q --on-error=halt -f none -s docs/specification/typing/typing-facts-tests.pl -g run_tests -t halt
```

To inspect an import in its project environment, run
`target/debug/veln-repo-typing-oracle --project-facts ROOT SOURCE [SOURCE ...]`.
Each `SOURCE` is a project-relative Veln file under `ROOT`. The project loader
supplies resolved declarations, including available dependencies. The command
prepares one type environment for the selected files and emits separate source
batches in argument order. Each batch includes only that file's expression
nodes, body signatures and private slots. It does not import another file's
numeric node IDs into the batch. `--corpus` loads the checked-in standard
package once and observes its tracked sources in that shared environment.
It also groups allowlisted cross-module explicit-call, arity and joint public
inference examples that run `check .` or `run main .` on an implicit project.
Each case keeps its own project: even human and JSON variants of the same case
do not share declarations. Allowlisted package examples that select their
own `veln.toml` root also use project observations for root-package files.
This includes the order desk backend (`examples/order_desk/README.md`) and the
distributed KVS package (`examples/distributed_kvs/README.md`), whose entry
points run from their respective package roots.
Their dependencies supply resolved declarations, but tracked `vendor/`
sources and other unselected case sources still use standalone observations.
For selected explicit-file cases the command's input list, not directory
contents, determines source discovery. The case must run from its own root
and select exactly its tracked Veln batches plus any selected shared fixture
sources. Specification runs with a tracked `fixture_effects.veln` at the
case root and the injected-effect worker isolation test use the harness's
[shared Veln fixture inputs](../../reference/toolchain-test-harness.md#scoped-effect-fixtures)
under their prepared names. It loads only support named by the command and
emits no separate batches for it. The multiple-handler cleanup precedence,
child cancellation restoration, and context failure restoration tests use the
two tracked files named by each `test` command, so the handler clauses and
their uses share the same resolved declarations. Multi-file observability
run cases likewise use their selected local modules, including nested paths.
The direct and unit conditional and paired-defer run cases load the tracked
Trace fixture named in their `run` commands, preserving the selected operation
signatures in `main.veln`. Formatter counterparts do not inherit those inputs.
Explicit import-alias checks likewise use the root source files named by
`check`. Those sources share the declarations selected by the package loader.
Vendor files are available through the case manifest but keep their own
standalone source batches. For example, `facade::handled()` uses the signature
in `api.veln`; the ambiguous `foo::value()` in the distinct-origins case has no
selected declaration.
Explicit qualified-ADT checks also use their listed sources. In the generic
alias case, the consumer receives `api::Box`'s declared parameter and payload
template from `api.veln`. In the qualified-path checks the nested module is
available to resolution without treating every qualified use as admitted.
The joint public admission boundaries, call admission, function selection
and prelude admission JSON checks share the implicit project selected by
`check .`. The loader's root source set must equal the tracked case sources.
A qualified call such as `library::touch()` can use its selected signature
and row; an ambiguous bare `clash()` still has no selected declaration.
The local source import, module import and implicit prelude qualified checks
likewise select the files named by `check`, including the nested source file in
the local source case. The HPACK fixture runs that explicitly select local
codec modules observe those files in one project; an import such as
`decode_header_block` then refers to the declaration in `hpack_fixture.veln`.
Single-file codec runs keep their existing input selection. The numeric
constants run selects only `main.veln`; its `std` imports supply published
module values such as `std::num::float::min`, without adding a source batch.
The two-, three- and four-route channel-first stream effects checks use only
`main.veln` as selected by each `check` command. Loading its `std` import
preserves the selected `net::read` declaration and its resolved nominal row
`std::net::IO`, without counting an extra source batch. Socket stream adapter
effect checks also observe only their explicitly selected `main.veln`. Both
plain and deadline-aware network calls retain the declaration's nominal row
at the selected identity.
A specification `check` that names only `main.veln`, optionally with
`--json`, loads declarations from the case project when the source has an
explicit `std` import not produced by parser recovery. The command must run
at the case root, and only `main.veln` is counted. This rule does not select
additional source files for directory checks or multi-file commands.
The explicit single-file filesystem I/O checks load the `std` imports of
`main.veln` for both admitted and refused capability calls. The positional
write, read and truncate host runs load only `main.veln` and the selected
`lexical_guards_test.veln`. The imported signatures supply declaration types
without adding standard-package bodies to those case batches.
The HTTP/2 effect and header-list checks use the `std` declarations selected
by their explicit `main.veln` commands, including network effect rows. The
outbound HPACK table-size run loads both `main.veln` and its selected
`hpack_fixture.veln`, preserving the codec declaration selected by the entry.
The single-file metric recording, no-op handler, traced-channel and
traced-task runs load the `std` imports of their selected `main.veln`.
Calls can retain their selected metric, log, observe and traced declarations
without counting standard-package bodies as case sources.
The wall-clock type resolution check also selects only `main.veln`. The
loaded prelude makes both the bare and qualified wall-time types available
in the selected `ClockRelay::round_trip` signature, with no extra source batch.
The dependency source variance checks likewise select only the consumer's
`main.veln`. Both use the same dependency identity, but the oracle supplies
its payload templates from each case's own manifest. In the positive case
`Producer<T>` contains a `T` value and an unrelated `fn() -> ()` field. In
the diagnostic case the field instead has type `fn(T) -> ()`, making the
parameter invariant. The [root comparison](#local-expression-certificates)
checks the widening between `Producer<State::Ready>` and `Producer<State>`
without reading a variance classification from the compiler.
The explicit-file schema diagnostic cases for decode, encode, validation and
companion privacy likewise load the support declarations named by `check`.
An observed selection failure can then distinguish an inaccessible target
from a missing target rather than inferring either from the absent signature.
For the private schema access check, the explicit input is the companion only.
Project discovery adds its matching `math.veln` target before analysis; no
other neighboring source participates.
The dependency schema alias reference cases and the MCP schema operation
boundary case observe root-package sources with the declarations from their
manifest dependencies. Nested and vendor packages are not source inputs of
that root and keep separate corpus batches. Each batch stays at its tracked
path in Git order, even when a nested root or case marker sorts between the
workspace sources. If a parse diagnostic prevents semantic analysis of a
whole source in the project loader, that source retains its standalone
recovery observations instead of losing its expression nodes.
The oracle does not run these cases. If the batch differs from the command’s
inputs, review the grouping before comparing coverage.
For a specification run case with a non-recovered `std::http2` import in
`main.veln`, the oracle uses the case project when its command runs at that
case root and selects exactly `main.veln`. Standard-package imports then
supply declarations for that source, including selected constructor payloads.
The selection adds no neighboring files or fixture inputs; cases not meeting
these conditions keep their previous observation mode. The oracle may observe
these independent projects in parallel, but emits their batches in tracked path
order.
Each tracked source contributes one source batch; an imported
declaration supplies a signature, not extra bodies or expression nodes.
The `--project-facts` fixtures are separate from the corpus.

The repository-only module observer in `veln-sema`
collects local source ADTs in the same resolved environment as function
bodies. It keeps nominal identity and declaration order for parameters,
variants and their payloads. A field can refer to a parameter position,
recursive self or a structural type template. A missing or ambiguous
variant, incomplete payload or quarantined declaration excludes the whole
ADT: the remaining tags cannot establish exhaustiveness. Registry variance
and inferred joins are not declaration inputs.

The [version 57 reader](typing-facts-v57.pl) reads `typing_facts(57).` followed
by ground `fact(Value).` terms as **data**, not executable Prolog. A change to
the wire vocabulary, field order or meaning requires a new version and a
matching reader. The [wire tests](typing-facts-tests.pl) exercise both an
admitted and a rejected application; CI also compares two independent corpus
exports byte for byte. These are transport checks, not typing proofs.

Local `source_adt(Identity,Parameters,Variants)` facts precede body facts.
`Identity` is the opaque token used by `resolved(Identity)` types. Each
`variant(Name,Fields)` retains its payload order. Within a field template,
`parameter(I)` selects the zero-based declaration position, even under a
nested type. For example, in `Pair<A, B>`, `Vec<B>` uses `parameter(1)`.
`self_type` denotes the declaring type applied to its own parameters.
The reader rejects duplicate parameter or variant names, an empty variant
list, out-of-range positions and parameter placeholders in node types.
Absence of a declaration does not imply an empty set of variants.

`declaration_owner(Id,Package,Module)` records a loaded function's package
and module when both are known. `Id` is the local or external declaration
key already used by the signature. A written call path does not establish
this identity.

`published_module_value(Identity,Annotation)` records the final closed
annotation for a selected module value. `module_value_reference(Node,Identity)`
associates an unrefined read with the selected package, module and declaration
name. An empty owner component stands for no package or no module. The
exporter performs the ordinary availability check before observing any body
and omits this identity for ambiguous, unavailable and refined uses.

`declared_nominal_row(Id,Builtin,Nominal)` records a closed written effect
list with at least one nominal label. `Id` identifies a local signature or
a selected external signature. Each nominal label resolves in that
function's package and module, not in the caller's imports. Each list
contains distinct labels of its indicated kind. The observer omits the
fact for an unbound or open row, an unresolved nominal path, or a finalized
signature that adds or removes labels relative to the resolved written list.
Absence is not evidence of purity.

`blocked_selection(Node,Namespace,Reason)` identifies the subject of a final
unresolved or ambiguous resolver diagnostic. `Namespace` is `value` or
`call_target`, and `Reason` is `unresolved` or `ambiguous`. The fact carries
no spelling, proposed declaration, argument types, or admission result.

`refused_pipeline_target(Node)` identifies a right-hand subject of a final
`type.pipeline_target` diagnostic. It does not encode the observed form.
`refused_operator_operand(Node)` identifies an operand with a final type
mismatch attributable to an operator. It carries no diagnostic text, span,
expected type, or whole-body outcome. Errors in an operand's own computation
and operator-specific value restrictions do not supply this fact.
`operator_integer_token(Node,Magnitude)` records the parsed nonnegative
integer token of a literal. Negations remain separate nodes. The fact does
not contain an evaluated divisor or count. `refused_literal_operand(Node,shift_out_of_range)`
records a matching final shift diagnostic at the count operand.
`refused_divisor(Node,Op)` records a matching final executable zero-divisor
diagnostic at the right operand for `Divide` or `Remainder`. An initializer's
literal-zero remainder diagnostic does not supply this fact. Neither refusal
fact replaces operand type evidence or proves the rule's value premise.

A `decision` or `pipeline_decision` has declaration origin `runtime` if the
compiler selected a qualified source-less standard symbol. Its target is the
canonical qualified name. This distinguishes runtime targets from unresolved
origins (`none`) and from source definitions with similar spelling. The
marker by itself supplies neither a signature nor a claim of admission.

A `selected_constructor(Node,Owner,TypeName,Variant)` records the declaration
selected for a payload call or a nullary constructor name independently of
its expected or synthesized type. `Owner` uses the nominal owner vocabulary;
`TypeName` is the unqualified declaration name. A selected nullary variant
can lack inferred type arguments. The fact records neither those arguments
nor admission or a standalone type for the callee syntax. An unresolved or
ambiguous constructor has no selection fact.

`selected_fixed_alias(Node,Decl,Name)` records the selected public alias at an
ordinary call's callee name. `Decl` is the terminal source declaration, also
used by the call decision, and `Name` is the selected published name. The fact
does not admit the invocation or give a standalone callable type to the name.

`selected_scheme_alias(Node,Decl,Source)` records the actual alias selected
at the callee name node of a direct call, before choosing an instance,
whether the call writes its ordinary type arguments or omits them.
`Decl` is the original source declaration. `Source` is `local(Key)` for an
admitted lexical binding, or `public_alias(Name)` for the selected published
alias. `scheme_alias_binding(Owner,Key,Decl)` gives the declaration retained
when an unannotated local alias is admitted. Neither fact supplies ordinary
type arguments, effect-row solutions or call admission. Direct declaration
calls and monomorphic shadows have no scheme alias selection.

`scheme_alias_initializer(Node,Decl,Source)` records a selected local or
published alias at the initializer name of an unannotated single-name
binding. It uses the same `Decl` and `Source` vocabulary as
`selected_scheme_alias`, but does not describe a type application. It records
selection before the binding is retained, not admission of the binding. A
`scheme_alias_binding` fact independently records the scheme that the binding
retained.

`runtime_constructor(Node,PayloadTypes)` records the closed payload list of
an exact selected compiler-provided nominal constructor without source or
type binders. It accompanies `selected_constructor` on that same occurrence.
Its types come from the selected descriptor, not from the expression's
annotation or result. The list is not a variant universe and provides no
variance information for other uses.
`runtime_constructor_template(Node,Arity,Payloads)` records the ordered
payload template of a selected source-less nominal constructor with one or
more type parameters. `parameter(I)` is a zero-based position within `Arity`,
`self_type` is the constructed base, and other payload types are declarations
rather than inferred instances. No expression context, specialization,
complete variant universe, or variance is supplied by this fact.

`selected_constructor_alias(Node,Terminal)` records the registered source
terminal of a selected nongeneric standard prelude alias whose identity
changes on exposure. It accompanies `selected_constructor`; it never replaces
the selected result identity. It supplies neither payload types nor variance.
`exposed_constructor_payloads(Node,Types)` records the closed payload
declaration at that selected exposure, with its already resolved nominal
identities. It does not read the operand contexts or provide a variant
universe.

`projected_constructor(Node,Committed)` distinguishes a context supplied by
aggregate construction from a context that fixes the constructor result type
arguments. The flag reports whether a completed constructor expression was
retained for Core; a failed payload or rolled-back application need not
retain it. The entry supplies no inferred argument or result type.

A `match_binding(Owner,Key,Type)` records the ground declaration type
retained for a match pattern after admission, using the same key as the
binding in `arm` and its resolved reads. This entry is emitted even when an
unrelated obligation makes the enclosing body fail. A rejected invocation
does not retain its tentative binding declarations. The fact does not
record a read, derive the scrutinee type, or identify its constructor.

A `completed_local(Owner,Key,Type)` records the ground type retained for
Core after an omitted local completes. It supplies neither an earlier
provisional substitution nor evidence that a particular use was admitted.
`Key` is the same binding key used by the `let` root or nested `decompose`
fact.

A `handler_entry(Node,Position,Target,Effect,Parameters,Retained,Arguments,Admitted)`
records the selected declaration for a handle entry. `Position` is its
zero-based written order; the node form `handle(Count)` includes the total
written entry count, including unresolved entries. `Arguments` lists its
construction expression IDs in order, including extra arguments in a wrong-arity application. `Effect`
identifies the handled nominal effect, and `Retained` is the declaration's
row, not the result of discharging the node. An entry without a resolved
handler or complete parameter types emits no `handler_entry`. `Admitted` is the local
construction-argument decision (including arity), not a body-wide outcome.
The fact does not report execution or effects left after handling.
`handler_selection_failure(Node,Position,Reason)` records the final lookup
outcome for an unselected position: `unresolved`, `private_companion_target`,
or `quarantined_import`. `unresolved` does not distinguish an absent path from
one with no visible handler. `quarantined_import` retains the case where an
invalid import suppresses a secondary handler diagnostic. A selected handler
whose construction arguments were refused still emits `handler_entry` with
`Admitted` false when its signature is representable.

`handler_signature_gap(Node,Position,Reason)` and
`operation_signature_gap(Node,Reason)` record successful lookup without a
complete parameter or result description. `quarantined` means the selected
declaration's signature was explicitly replaced with recovery types by
annotation validation; `incomplete_type` asserts no such cause. Neither
fact includes a type recovered at the use or an argument decision.

A `schema_operation(Node,Identity,Shape,Admitted)` records a selected
schema helper by its resolved schema identity within the source's environment.
`binary_decode(Record)`, `binary_encode(Record)` and `neutral_encode(Record)`
retain the declaration-derived record. `refined_validate(Erased,Refined)`
retains the validated input and declared refined output shapes. They do not
record an operation's result wrapper. Admission describes the immediate
operand checks, not the enclosing body or evaluation of schema predicates.
The oracle omits the fact when no eligible helper or complete record shape is
available. `schema_selection_failure(Node,Reason)` distinguishes an unresolved,
private, wrong-kind or ambiguous target from `selected_without_helper`: a
visible schema was resolved, but the requested helper is unavailable. It is
emitted only for a nonempty path with a final schema-operation error at that
node, not for rejected operands of a selected schema operation. The selection
status describes the observed declaration environment; it does not establish
that the corpus loaded all of a case's inputs. These facts alone do not count
as an expression check.

Each `source(Path,SyntaxDiagnosticCount)` starts a fresh ID namespace and
`end_source` closes it. A function's `signature` records its declaration ID,
name, parameter names, variadic flags and types, result type, effects and body
failure flag. `root(Owner,Kind,Id)` identifies expression and let initializers
in body order, descending into deferred bodies. Each `param(Key,Name,Rest,Type)`
and single-name `let(binding(Key,Name),Annotation)` includes its declaration
key. Other patterns use `pattern`. A resolved local value read has the form
`local(Key,Name)`. Other paths keep `name(Segments)`. The reader rejects
the previous header and decisions without a declaration slot.

In project mode, `external_signature(Id,Path,Name,Params,Return,Effects)`
records a referenced declaration with complete written parameter and result
types. The declaration key is outside the file-local AST ID range because
numeric node IDs can repeat between files. The oracle also distinguishes
package owners before classifying a source or declaration as local: a
dependency's `main.veln` does not become part of the root `main.veln` batch.
A call or reference retains the key for the declaration selected by the
checker, not a name search in the fact reader. A generic external signature has the same `binders` record as
a body signature, but there is no external body failure or admission flag.
Missing signatures and unresolved declarations do not certify a call.

`local_target(Callee,Key)` attaches a monomorphic local binding to the
callee's `name` node. For example, in `let g = f` followed by `g()`, the
read of `f` keeps its own key and the target has the key of `g`. The
call's declaration slot remains `none`. Neither the target nor the absent
declaration alone establishes that the invocation succeeded.

`deferred(Id)` identifies each expression or initializer directly inside a
`defer`, including the operand of a short statement. The marker precedes
the node. For a deferred body inside `begin` or a conditional branch, the
node is a child of the block, not a new function root. Descendants inherit
the restriction through child IDs; a later sibling outside the deferred
body does not. The marker says nothing about type correctness or whether
cleanup runs.

`defer_layout(Container,Lines)` preserves statement order and nesting in a
function, `begin`, or branch that directly contains a `defer`. `Container`
is the function or block node ID. `line(Id)` denotes an expression or let
initializer. `defer(Lines)` denotes one registration at its position in the
list. Its body can include a nested registration even when the checker rejects
the nesting. For example, `[defer([line(A),defer([line(B)])]),line(C)]`
places `B` inside the registration that also contains `A`. This differs from
`[defer([line(A)]),defer([line(B)]),line(C)]`, which places them in separate
registrations. The layout flattens to the existing root or block-child
order, with `deferred` markers on direct deferred lines. The layout depends
only on syntax, not on which statements the checker admitted.

Every generic declaration adds `binders(Id,Names,Effect)` after its
signature. `Names` lists ordinary binders in declaration order, even if the
first parameter mentions the last binder. `Effect` is `none` or `some(Name)`.
An effect-only function has an empty ordinary list; a nongeneric function
has no binder record. These are written names scoped to a declaration, not
substitutes for rigid identities in observed types.

A private function with an omitted parameter or result adds
`omitted(Id,Keys,Result)`. `Keys` lists just the unannotated parameter keys
in declaration order; `Result` is true exactly when the return annotation is
absent. For example `fn relay(x, y: Missing) -> Int` contributes the key of
`x` and `false`, even if the type of `y` cannot be resolved. Public functions,
tests and fully annotated functions have no such record. An omitted slot may
have a ground type in the final signature; this fact does not explain its origin.

`arm(Match,Result,Pattern)` associates a match node and an arm result with
its pattern. `decompose(Initializer,Annotated,Pattern)` identifies destructuring
lets and lets nested in `begin` and branch bodies. `Annotated` records whether
there is a written annotation. Single-name body roots retain `let(binding(...),...)`
instead. Patterns preserve `binding(Key,Name)`, `fields([Label-Pattern,...])`,
`variant(Path,Arguments)`, `wildcard` and literal kinds. The path is written
syntax, not proof of a resolved constructor. These records neither assert a
binding type nor distinguish values of the same literal kind.
`written_local_annotation(Initializer,Text)` retains the source annotation
of a `let` nested in a `begin` or branch body, including within its deferred
lines. `Initializer` is the same key used by `decompose`. The text can name
an unresolved type or have invalid arity; it is not a resolved type, a
recovered expected type, or an annotation admission decision. Body roots
retain their annotation in `root` instead.
`resolved_local_annotation(Initializer,Type)` retains the complete accepted
written type at either kind of `let`. The type is resolved in the annotation's
owner before comparing the initializer. For example, two written `Ask`
labels in distinct modules can resolve to different effect identities.
This fact is absent for unannotated bindings, unavailable or rejected
annotations, and recovery-only types. Its presence does not imply a
successful assignment, a committed call instance, or the binding's final type.

`helper(CalleeId,Name)` identifies the selected contextual prelude signature
for a name node, including qualified calls. It does not certify the arity,
arguments, effects or returned type. A local callable with the same spelling
does not produce this fact. Ordinary declarations still use `decision`.

Parameter observations follow declaration order. For `param(Key,Name,true,Type)`,
`Type` is the variadic element type, not the `List<Type>` bound in the body.
Even in a rejected declaration, a misplaced variadic marker does not move
fixed parameter types to other slots. If multiple parameters are variadic,
the recovered signature supplies only the last element type. Earlier
variadic slots have `none`. The [wire tests](typing-facts-tests.pl) compare
these observations with the corresponding body reads.

`node(Owner,Id,Form,Children,Expected,Synthesized,Effects)` uses the AST's
ordered child IDs and preserves missing and unsupported forms. `none` in a
type slot means unavailable, never a type. Non-scalar nominal types carry
compiler identity, including rigid binders. Written path segments and explicit
argument syntax describe the form, not evidence of successful resolution.
`decision(Id,Target,Declaration,Arity,Admitted,Evidence)` records the target
symbol, origin, arity and admission flags and per-argument evidence. An
origin of `some(DeclarationId)` identifies a function in the current source
or a selected external signature.
`prelude` identifies a selected source-less generic scheme; `none` supplies
neither identity, including calls through local parameters.
`pipeline_decision` has the same fields but its ID is the right-hand call
of a pipeline and its argument evidence includes the injected first operand.
The right-hand node retains the invocation's own effects, while the binary
node carries the expression's expected and synthesized types. The right-hand
call does not have a standalone result.
`performed(Id,Effect,Operation,Parameters,Result,Admitted)` retains the
resolved operation's nominal effect identity and complete parameter and
result types. Its admission bit describes only argument checking, not the
surrounding body or whether the operation's effect escapes a handler.
`prelude_scheme(Symbol,Binders,EffectBinder,Callable)` supplies the declaration
input once per selected source-less generic prelude symbol in a source. It
preserves declaration order, fixed and variadic parameters, result and
callable row before substitution. An origin of `some(DeclarationId)` for a
shadowing local declaration does not produce a prelude scheme fact.
`instance` adds ordinary arguments, row bindings and
result to the callee ID. In a value position, `reference(Id,DeclarationId)`
identifies a selected source function by terminal declaration, not by path
spelling. Selection alone does not imply successful instantiation.
`value_instance(Id,Arguments,Callable)` records the ordered ordinary arguments
and entire callable type of a committed generic value, not the result of a
call. The two records are independent: a builtin has no source declaration,
and a monomorphic reference needs no instance.

`handler_clause(Owner,Effect,Operation,Params,Result,Failed)` begins an observed
operation clause. Its committed `match_binding` and `completed_local`
declarations precede the single `root(Owner,expr,Id)` and its expression
observations, with the same scope and rollback boundaries as in a function. The resolved operation supplies the nominal identity and
result type before checking the clause body. `Failed` records the clause's
body or retained-effect failure, not success of the whole handler declaration.
An unresolved operation or a clause with invalid argument bindings retains
only the tree. Clause owners are not callable or private signature slots.

`Params` records admitted handler context and operation arguments in that
order as `param(Key,Name,false,TypeOrNone)`. The selected scope key, not the
name, identifies a local use even when names coincide. `synth_local` compares
those reads against their selected declarations; `check_synth` compares the
root against the operation's declared result. Unknown parameter types do not
certify reads. These checks do not compare exhaustiveness of the handler
declaration or evaluate clauses.

`module_initializer(Owner,Result,Failed)` supplies the resolved written type
of an initializer over scalar/unit literals, numeric negation, structural
records and selected published value references admitted by the initializer
grammar. A reference uses the selected dependency's published annotation,
including when its type is incompatible with the initializer's written type.
Its expression root and tree use the ordinary expression certificates,
including `synth_module_value`, `check_synth` and scoped assignment.
`Failed` records the local expression check; it says nothing about publication,
visibility, collisions or dependent declarations. Initializers with unresolved
annotations, constructor references, unavailable dependencies, or forms rejected
by the grammar retain only the tree. Neither kind contributes callable slots.

The corpus enumerates tracked `case.toml` markers and `.veln` files under
`examples/`, `crates/veln-cli/tests/toolchain_cases/` and
`crates/veln-stdlib/veln/` in Git index order. `invalid_utf8(Path)` counts as
a source without a tree. `end_corpus(Cases,Sources)` checks both totals.
Markers include cases with no source. This checks individual modules, not the
harness's project assembly, generated inputs, import resolution or process
exit status. File paths are repository relative. Input order and IDs are
stable for identical inputs, not across source edits.

## Local expression certificates

Run the [certificate checker](certificates.pl) on the same versioned stream:

```sh
target/debug/veln-repo-typing-oracle --corpus | swipl -q --on-error=halt -f none -s docs/specification/typing/typing-executable.pl -t halt -- --certificates
```

For the [literal forms](typing-fixtures/expressions/accepted/literals.pl),
`synth([],literal(Kind),Type,Row)` derives the type without compiler facts.
`synth_int`, `synth_float`, `synth_bool`, `synth_string` and `synth_unit`
each give the corresponding scalar type and an empty row. `check_synth`
requires the synthesized type to be assignable to the expectation. For
example, checking an integer against `float` [fails](typing-fixtures/expressions/rejected/literals.pl);
the expectation does not convert the value.

For a [local read](typing-fixtures/expressions/accepted/locals.pl),
`synth_local` derives `T` and the empty row from `bound(Key,T)` and
`local(Key)`. The checker selects the declaration by key within one function,
not by name. It rejects duplicate keys and inconsistent spellings. A fixed
parameter supplies its signature type. For a single-name `let` root, use
the initializer's expected type if annotated and its synthesized type
otherwise. These are premises for later reads, not a claim that a rejected
initializer supplies valid inference evidence. For a [variadic parameter](typing-fixtures/expressions/accepted/locals.pl),
`synth_variadic` wraps the signature's element type in compiler-owned `List`.
For example, reading `xs: ...Int` gives `List<Int>`, not `Int`.

In a match arm, `arm_unchanged_empty` and `arm_unchanged_distinct` keep a
binding's original type when no enclosing arm can refine its root. An
ordinary transparent local alias retains its source binding's key. A match on
a computed expression does not refine a local root; a field path is treated
conservatively as potentially affecting its entire root. Unknown roots and
reads sharing a narrowed root are not certified by that comparison. In a
successful body, a constructor arm with only binding or wildcard payloads
narrows a read of the matched stable local or a transparent local alias of
that root to the single tag. The match may select the original or an alias.
Neither a different root of the same type nor a path within the root shares
this whole-binding comparison. `arm_base_constructor`, `arm_singleton_constructor` and
`arm_set_constructor` require the tag to fit the binding's declared variant
domain. The checker also requires a resolved constructor and matching payload
arity; it does not derive the tag from the read. `arm_residual_variants`
checks a final wildcard or binding catch-all after one or more valid distinct
constructor arms. It starts with the feasible domain of a written parameter
or its direct field path, subtracts each preceding constructor and checks
the remaining singleton or finite union. The match can select a transparent
local alias of the whole parameter, and the read can select an alias of the
same root whose declared type agrees with the parameter's domain. An alias's
wider declaration cannot enlarge the seed. The check requires a successful
body, irrefutable payload patterns, and no enclosing match on the same root
at the point that supplies the constructor or residual evidence. A later
read carries that evidence through up to eight nested matches on computed
subjects or other known roots. A nested match on the same root, including
through a transparent alias, or a subject with unknown root does not carry
this evidence. For a binding catch-all of the whole parameter, `bind_whole` gives the new
binding the computed residual. A read of that key in the same arm is checked
against this result, not against the full parameter type or a retained binding
observation. The checker does not derive catch-all bindings of field paths or
start from an inferred local root.
The checker stores at most eight distinct known roots per nested scope, then
leaves that scope unmodeled.

For composite reads, `check_synth` also checks assignment at typed roots.
For example, a read of `{a: Int, b: String}` can supply `{a: Int}` but the
[reverse direction](typing-fixtures/expressions/rejected/locals.pl) fails.
This compares the body list for a variadic read, not its element. A read
with an [unsupported comparison](typing-fixtures/expressions/unmodeled/locals.pl),
such as unequal arguments requiring unknown source variance, counts only
as synthesis.
The [observation adapter](observed-types.pl) preserves nominal identities
and rigid binder tokens, compares fields by name and compares variant and
built-in effect sets independently of order. An unresolved union or a
function row outside the closed built-in domain cannot establish the binding.
An unannotated empty record can still become a dictionary. An unannotated
function initializer need not have its final effects. Neither supplies a
fixed type for this check. A completed local declaration can instead supply
`synth_local` at a standalone typed root. The checker still derives the
read from that binding and tests assignment in the usual direction. For
example, after `let xs = []` and `let fixed: Vec<Int> = xs`, a later
`let other: Vec<String> = xs` continues to read `Vec<Int>` and fails the
assignment. An earlier read in a rejected invocation may carry only a
provisional type from that invocation; the final declaration does not
certify it. A bare argument to an admitted standalone fixed call also uses
`synth_local` if its independently compared parameter type exactly matches the
completed declaration. It does not use the read's result type to establish
completion. After both the invocation and that read have been checked, later
reads of the same declaration in a successful body can reuse the witness.
A [verified delayed vector context](#vector-elements) also supplies its first
read and permits reuse after that read.
The read must be outside a deferred scope and its root must be unchanged by
any active refinement. An earlier read cannot reuse a later witness. Nested
calls, deferred scopes, and match arms do not supply this witness. Within a
`match` arm, ADT and variadic bindings can have an
arm-local refinement, including through aliases. A payload or record
subpattern binding has its own root; a complete binding catch-all shares
the scrutinee's root. Once a binding type is available, `arm_unchanged_distinct`
checks reads whose root differs from all active refinements. A nested match
can refine its own payload binding; it does not refine another root with
the same declared type. Unsupported residual and alias refinements remain
separate from proved unchanged reads.

For the resolved hidden call-site binding, `callsite_location` supplies the
structural `SourceLocation` type from [Call-site Declarations](../call-site-declarations.md#declaration-behavior).
The fact adapter identifies the binding with the owner-scoped `callsite-<id>`
key; the identifier spelling alone never supplies a declaration. An ordinary
parameter or local named `callsite` uses the normal binding lookup. The certificate
checks the record fields through `synth_local`, including in a failed body.

Each modeled literal or local read must have no children or direct effects. If a synthesized
type is present it must match the rule, even in a failed function body.
A root must immediately precede its node. Check compatibility for an
annotated single-name `let` with a modeled expectation, or a non-deferred
expression root whose observed expectation matches the return type.
For composite local reads, `check_synth` uses the same type as `synth_local`
or `synth_variadic`. When the source declaration supplies variance,
`assign_resolved_source` compares unequal arguments in that assignment.
For example, a covariant `Box<{a: Int, b: Bool}>` read fits a
`Box<{a: Int}>` root, but not the reverse. Without the declaration evidence,
only synthesis is checked. Other roots can be discarded expressions or
occur in deferred bodies.
An incompatible root requires a failed body. A compatible root does not
require a successful body: an unrelated expression may have failed. The
body flag alone cannot establish the location or cause of a rejection.

The CI summary divides checked nodes by **all** emitted expression nodes.
It separates synthesis alone from compatible and incompatible roots and
requires both root outcomes in the corpus. It reports unsupported forms,
missing declarations (including unsupported pattern bindings), missing binding
types and absent synthesis separately. None counts as a successful check. The [certificate tests](typing-facts-tests.pl)
exercise corrupt observations and missing witnesses. These checks do not
establish that every expected type was supplied or that every rejection
was justified.

### Vector elements

`synth_vector` requires a nonempty list of contributions. With no context,
`contributions_next` folds a column and `contributions_done` returns its
result. `contribution_same` retains identical types, even a singleton. For
`Option`, `List` and `Result` with identical stable arguments, a base and a
tag give the base in either order. `contribution_forward` and
`contribution_reverse` combine the two [distinct tags](typing-fixtures/expressions/accepted/inferred-tags.pl)
of the same builtin to give its base. For example, `[Some(1), Some(2)]`
retains `Some`, while `[Some(1), None]` infers `Vec<Option<Int>>`.
A [source ADT](typing-fixtures/expressions/unmodeled/inferred-tags.pl)
need not have only two variants. A body failure also leaves the admitted
tag contributions unknown; the checker skips such inferred joins.

`check_vector` permits an empty list when the expected element is known.
For a complete nominal element target it uses the [contextual assignment
rule](#conditional-results) on every element. For example, `[Some(1), None]`
can check against `Vec<Option<Int>>` but not a vector of `Some` alone.
The [certificate](collection-certificates.pl) compares that expectation
with every child. Without context, earlier contributions can supply later
expectations, so the check uses child results rather than requiring every
child expectation to be absent.

`check_delayed_empty_vector` checks an empty, unannotated local initializer
against a later `Vec` context. In a successful function the first read of the
binding can be the entire initializer of a standalone annotated local, the
final expression with a complete declared return type, or a bare argument
to a checked call at a standalone expression or local initializer. The call
must have a selected source declaration and written fixed parameters. A
written ordinary type application instantiates those parameters without using
the observed inference instance. When ordinary type arguments are omitted,
a written parameter with no rigid binder supplies the same context for the
original declaration or its resolved alias. For example, in
`pick(values, false)`, a selected `fn keep<T>(values: Vec<Int>, tag: T) -> T`
fixes an earlier `let values = []` to `Vec<Int>`, independently of the
`Bool` inferred for `T`. The invocation itself must have an admitted
certificate. When its result is checked against a written local or function
result type, the result must also be assignable to that type. Parameters
that depend on inferred type arguments and signatures with a row binder do
not establish this argument context. The certificate uses the written type,
then compares the completed declaration
and the read's expected and actual types. It checks the initializer's type if
one was retained; a synthesis observation is not required on the earlier
empty literal. These checks count as `delayed_context`, not synthesis. An
earlier read in an unsupported position or a deferred use leaves this
successful-body comparison unavailable.

A failed function can still supply `delayed_vector_context` for the first
read after a [certified argument-block refusal](#refusal-in-an-argument-block).
The binding's earliest recorded read must occur inside an argument of the
refused, standalone non-deferred root call. Reads inside that same invocation
do not supply committed context. The next read outside that call must be
an entire annotated initializer or the sole argument of an admitted,
explicitly applied selected call in a discarded expression root. For that
call a fixed written parameter supplies `Vec` context after instantiating
its ordinary arguments. A row binder does not prevent this comparison if
the invocation certificate independently checks the call. This comparison
is restricted to `Vec` of a primitive literal type. It does not skip an
intervening read with no modeled context, even if a later annotation would
complete the binding. An example is a rejected call whose argument checked
`keep<Int>(values)` followed by a separate admitted `keep<String>(values)`.
The observed completed binding, later read, and any retained initializer type
must agree with `Vec<String>`, selected independently of the earlier read.

For an unannotated function-body root that still has no synthesized vector
type, the coverage report first separates cases whose first recorded read
is inside a supplied argument of a selected ordinary call with a refusal
observation (`vector_read_in_refused_argument`). Other roots are separated
by whether a completed `Vec` type was observed (`vector_completion_context`)
or not (`vector_completion_observation`). These reasons describe evidence
at distinct sites. A refusal observation alone does not establish which write was rolled back;
a completed type does not establish how the local acquired it. All remain
`missing`, not checked or excluded.

The first read can also be the final expression of a two-way `if` branch
or the direct result of a `match` arm. The conditional root must be an
annotated local initializer or the final expression with a written function
result. For example, in a function returning `Vec<Int>`, a final `match` can
have an arm whose result is `if flag` with `items` and `[1]` as its branch
results, where `items` was initialized with `[]`. Each `if` and `match`
on this path must pass a contextual result check against the same written
root type. The first read and completed declaration must have that type too.
A selected standalone call can give the argument its starting context,
which then passes through the same conditional result edges. A discarded
conditional, a condition or scrutinee, and an argument to an unverified
invocation are not sources of this completion witness.

In a standalone unannotated initializer or a final expression with an
omitted function result, `[[1], items]` and `{1: [1], 2: items}` can complete
an earlier `let items = []`. The certificate requires the read to be the
second vector element or second dictionary value and the first read of that
binding. It derives the type from the preceding nonempty vector of scalar
literals and recomputes the collection result, using scalar literal keys for
a dictionary. It then compares the result, contributions and completion
with the observations. Neither the inferred function result nor the later
read type supplies type input. An earlier read, reversed element order,
other peer forms or a failed body do not provide this witness.

A [format-neutral schema encode](../source-surface.md#schema-operations) can
instead fix an entire record. The [record completion certificate](schema-record-completion.pl)
compares an unannotated record of empty vectors (including nested records)
when its first read is the bare operand of `encode` in a standalone
unannotated local initializer. For each field it projects the required type
from the selected schema and applies `check_record` or
`check_delayed_empty_vector`. It then checks the encode's result and admission
and compares the completed binding and the first read with the projected
record. Empty fields and enclosing records count as `delayed_context`;
none has to synthesize a type at its original initializer. Earlier reads,
mixed initializers, failed bodies and other consumers do not establish this
completion witness.

For example, `[0, false]` cannot synthesize `Vec<Int>`. Scalar conflicts
count as `incompatible_collection` only in failed bodies. Identical composite
contributions are checked for records, rigid types and nominal applications
built from this domain. Function types, unequal
argument joins, unresolved children and recovery provenance are outside
this check. See [examples](typing-fixtures/expressions/rejected/vector.pl).

### Source variant joins

For an inferred vector element, dictionary column, `if` or `match` result,
`source_union` checks the union of contributions with the same resolved local
ADT identity and identical type arguments. For example, if `Color` declares
`Red`, `Green` and `Blue`, repeating `Red` retains the singleton. Combining
`Red` and `Green` [retains both tags](typing-fixtures/expressions/accepted/source-tags.pl),
not the [whole type](typing-fixtures/expressions/rejected/source-tags.pl).
Adding `Blue` produces `Color`.

The [checker](source-joins.pl) assigns a bit to each declared tag in canonical
name order, independently of display order. `union_masks_next` combines the
child masks. `union_singleton`, `union_partial` and `union_complete` select
the result. `source_conditions` also requires boolean guards. `source_columns`
checks keys and values separately, even when only one column needs a source
union. An absent declaration, fewer than two declared tags, unequal arguments
or a failed body cannot establish a source union. A complete expectation uses
assignment instead of this inference rule.

### Dictionary contributions

`synth_dictionary` and `check_dictionary` use the [vector contribution
domain](#vector-elements) independently for keys and values. For example,
`{"k": 1}` synthesizes `Dict<String, Int>`, not `Dict<Int, String>`.
The checker splits alternating children before comparing the expected key
and value at each position. With complete nominal targets, `accepts_next`
checks [both columns](typing-fixtures/expressions/accepted/nominal-collections.pl)
independently. A compatible key cannot compensate for an [incompatible
value](typing-fixtures/expressions/rejected/nominal-collections.pl) or vice versa.
Only after checking every child context can repeated entries share a proof.
Only a dictionary expectation lets an empty
record participate here. Later constraints on an unannotated `{}` require
separate binding evidence. See the [dictionary fixtures](typing-fixtures/expressions/accepted/dictionary.pl).

### Body results

For a `begin` or direct conditional branch, `body_tail` gives the block
its final expression's type. Only that expression receives the enclosing
expectation. For example, `false` followed by a final `1` yields `Int`.
Replacing `1` with `let x = 1` instead gives unit by `body_empty`, as does
an empty body or a final `defer`. For an omitted private return, a last
binding or deferred root likewise uses `body_empty`: neither the operand
nor an earlier discarded value supplies the result. A later ordinary tail
replaces this unit result. A [non-unit observation](typing-fixtures/expressions/rejected/bodies.pl)
for a body without a final expression fails the certificate. The
[body checker](conditional-certificates.pl) uses the immediate statement
markers, not the inherited restriction on propagation inside a cleanup.
It checks direct effects on the block itself, not the effects of its
children. A missing final type cannot establish an expression result.

### Conditional results

`synth_conditional` and `check_conditional` require Boolean conditions and
a [contribution join](#vector-elements) of branch types when inferring a result.
`synth_match` uses the same join on arm results. For
example, omitting `else` adds a unit alternative, so an `Int` branch fails
even with no surrounding expectation. See [conditional fixtures](typing-fixtures/expressions/rejected/conditional.pl).

With a complete target, `check_conditional` and `check_match` use
`accepts_next` and `accepts_empty` to require assignment from every result
to that target. For example, `Some` and `None`
[can both contribute](typing-fixtures/expressions/accepted/alternatives.pl)
to `Option<Int>` but [not to its `Some` refinement](typing-fixtures/expressions/rejected/alternatives.pl).
Even repeated `Some` results must retain the parent expectation as the
contextual result. In successfully checked bodies, the certificate also checks
results in the [scoped assignability domain](#direct-calls), such as a branch
of type `Box<{x: Int, tag: Bool}>` against `Box<{x: Int}>` when the declaration
establishes covariance. Missing variance for unequal source arguments and
failed bodies outside the original alternatives domain remain unsupported.
A contextual check does not establish what would be inferred without it.

The [checker](conditional-certificates.pl) checks every condition context
and propagates a supplied context to each branch with an explicit `else`.
Without `else`, it checks unit branch contexts instead. In inference mode,
branch results can provide context to later branches. Missing parent and
child observations, unequal composite joins and the statements producing
each branch value are not established by this judgement.

### Postfix projection

For [result propagation](../types.md#result-propagation), `synth_try`
projects the exact success type even from an `Err` singleton. `try_error`
also checks error assignment. The [certificate](propagation-certificates.pl)
compares the projected type with the success type in the operand's reported
`Result`. It does not establish where that operand type came from or whether
checking admitted the value. With a complete enclosing `Result`, it also
uses the [direct argument comparison](#direct-calls) from the operand error
to the enclosing error. Without that enclosing type, the projection check
does not establish error compatibility. A recovered contextual type that
differs from the reported operand's success type is not counted as synthesis.
For example, `{a: Int, b: Bool}` can propagate to `{a: Int}`, but the
[reverse fails even for `Ok`](typing-fixtures/expressions/rejected/propagation.pl).
A complete local source declaration also supplies the variance of nominal
error arguments; `Failure<{a: Int, b: Bool}>` can propagate to
`Failure<{a: Int}>` when `Failure<T>` has payload `T`. Unequal source type
arguments without variance evidence remain
[unsupported](typing-fixtures/expressions/unmodeled/propagation.pl).
Incompatible errors require a failed body. A success
expectation supplies the first argument of the operand expectation, with
the enclosing error as its second. Even under that expectation, the
[certificate fixture](typing-facts-tests.pl) distinguishes the actual success
refinement from a broader expected type. No effect belongs to projection itself.

`try_literal_requires_result` refuses a direct primitive literal (`Int`,
`Float`, `Bool`, `String`, or `()`) without a propagation expectation. The
literal's core kind supplies the refusal evidence. The certificate compares
the literal's retained type, requires a failed body, and checks that the
unhinted projection has no synthesized type. A literal with no observed type
or with a projection expectation is not included in this refusal certificate.

A failed body may retain an expected type different from the payload for
recovery. Such projections do not count as payload checks. Scope is checked
first: `try_deferred` forbids propagation at each `deferred` root and all
its descendants, even without a synthesized type. A successful enclosing
body then fails the comparison. A failed body counts once as
`forbidden_propagation`, not as a valid payload or proof of any diagnostic
code. `try_ordinary` allows the usual payload and error checks outside that
subtree, including subsequent expressions in the same function.

### Pattern bindings

In completed function and observed operation-clause bodies,
`binding_type(T,Path,U)` derives the type `U`
of a [binding](typing-fixtures/expressions/accepted/bindings.pl) from its
scrutinee or initializer type `T`. An annotated let uses the observed
expectation instead. `bind_whole` preserves the entire type. `bind_field`
selects a field by label. `bind_payload` and `bind_singleton` use the builtin
constructor positions: the sole payload for `Some`, `Ok` or `Err`; the element
and the complete list for the head and tail of `Cons`. A mismatched position
or missing label [does not derive a binding](typing-fixtures/expressions/rejected/bindings.pl).

For a bare or type-qualified local constructor, `bind_source` substitutes
arguments in declaration order throughout the selected payload templates.
The extra self binder denotes the instantiated base, not the matching
singleton. For example, matching `More(B, Option<{n: A}>, Chain<A, B>)`
in `Chain<Int, String>` binds the first payload as `String` and `n` under
`Some` as `Int`. `bind_source_singleton` and `bind_source_set` require
the selected tag to belong to the refinement. Only an exact payload count
allows the checker to descend into the supplied subpatterns.

`selected_pattern(Match,Arm,Path,Owner,Variant)` records the selected source
owner and tag for a qualified payload constructor. `Path` runs from the arm
pattern to that constructor: `[]` selects the root, `field(Label)` enters a
record field, and `payload(Index)` enters a zero-based constructor payload.
A malformed or quarantined enclosing constructor does not publish nested
selections. A rejected enclosing invocation rolls back both selections and
completed pattern bindings.

In a successful body, the checker starts from the complete scrutinee type.
It applies `bind_field`, `bind_payload`, or the source payload rules at each
step; the path locates a selection but supplies no type. At a selected
constructor, `bind_source` and its refined-domain counterparts require the
observed nominal owner, a loaded payload template, an admissible tag, and
exact arity. An incompatible selection does not fall back to a same-spelled
constructor. Written qualifiers are not independently resolved. Missing
source templates and projections in failed bodies are not checked this way.

The certificate compares later reads by declaration key, even if an inner
binding shadows an outer one. It counts reads, not patterns. If projection
is not modeled, a committed match declaration can instead supply `bound(Key,T)`
for `synth_local`. This includes reads in a failed body when its pattern
binding survived, but not bindings lost when an enclosing call rolled back.
An independently derived type takes precedence. A committed declaration
alone does not check imported constructor resolution, unsupported projections,
arm-local refinements, or pattern admission. A failed derivation is not by
itself evidence of compiler rejection. This binding projection assumes
name resolution and does not verify exhaustiveness or scope. The separate
[divisor certificate](#constant-integer-divisors) checks lexical visibility
when it uses a constructor payload as operand type evidence.

### Match results

For a nonempty list of arm results `arms(Ts)`, `synth_match` requires a
common type in the [vector domain](#vector-elements). `check_match` also
accepts [contextual alternatives](#conditional-results). The [checker](conditional-certificates.pl)
checks each arm's recorded expectation when the parent has one. Only then
does it check each distinct result type once against that target, keeping
proof depth independent of repeated arms. It skips
the scrutinee when forming the result and reports unsupported joins and
missing results separately. An incompatible modeled arm requires a failed
body. The rules do not establish pattern coverage, binding or refinement.

### Fixed string concatenation

[`runtime_string_concat`](../prelude-helpers.md#prelude-helpers) checks the
selected compiler-known `string::concat` target as a pure call with two
`String` parameters and a `String` result. The direct invocation certificate
checks positional contexts, arity, immediate admission, retained result and
empty row. It does not check the returned text or apply the signature to
source declarations of the same name.

### Fixed stdio invocations

The `runtime_stdio_print`, `runtime_stdio_println`, `runtime_stdio_eprint`
and `runtime_stdio_eprintln` rules take their signatures from
[Stdio Calls](../effects.md#stdio-calls). Each takes one `String`, returns
`()` and contributes `stdio` only when its immediate invocation is admitted.
The direct call checker compares argument context, arity, retained result,
admission and invocation effects. `target_runtime` checks that the selected
qualified name is an invocation target, not a separately typed function value.

The rules require a selected runtime declaration. A source function with a
similar name uses its own declaration. Runtime output, enclosing effect
obligations and other runtime signatures are not checked by these rules.

### Fixed process invocations

`runtime_process_args`, `runtime_process_env`, `runtime_process_cwd`, and
`runtime_process_exit` compare the fixed signatures at selected direct
calls. `cwd` returns the builtin `Path` in `Result` with the runtime
`ProcessError` identity; a conflicting local declaration with that identity
is not a witness for the runtime signature. A matching value count and
assignable arguments admit an invocation with `process`; wrong arity or
incompatible arguments refuse it without a retained invocation effect.
The comparison neither reads the process environment nor runs or terminates
any program.

### Fixed time invocations

The [`time` boundary](../effects.md#network-and-time-boundary-calls) supplies
fixed declarations for clock reads (`runtime_time_monotonic`, `runtime_time_wall`),
deadlines and waits (`runtime_time_timeout`, `runtime_time_deadline_after`,
`runtime_time_deadline_at`, `runtime_time_wait`, `runtime_time_wait_cancellable`),
and cancellation (`runtime_time_owner`, `runtime_time_token`,
`runtime_time_cancel`, `runtime_time_cancelled`). `WallTime` is a structural
record. `Deadline`, `CancelOwner`, `CancelToken`, and `CancellableWaitOutcome`
use their resolved nominal identities. The comparison skips a signature if
a source declaration in the observations claims one of those same identities.
The direct invocation comparison checks arity, parameter contexts, admission,
retained result and the `time` effect, not clock values, deadlines elapsing,
or runtime cancellation behavior.

### Channel construction and receive invocations

For the selected compiler-known `channel::recv`, `recv_receiver_item`
selects the item from the operand's `Receiver<T>`. `recv_context_item`
uses a complete expected `Option<T>` only when a receiver type is unavailable.
`recv_types` relates the receiver and result by their resolved ownership and
identical item type. `channel_result_assignment` compares the candidate result
with a result expectation using ordinary assignment. A conflicting item
context selects the parameter for checking refusal, not admission.
`recv_admission` requires that receiver type and adds `concurrency`. The
certificate compares both types, admission and the target role. It does not
take the item from the observed result. An unavailable receiver type, a
runtime identity shared with a source declaration, unresolved binders, or
recovery-only operand evidence remains outside the source comparison.

`bounded_signature` uses the same item type in the `rx` and `tx` fields and
requires an `Int` capacity. Independently selected inputs are a complete
expected pair or a single closed written type. The compact primitive and
immutable builtin fragment is read directly; another closed type requires
`resolved_type_arguments` from the validated caller annotation. The checker
compares the result, the capacity expectation, invocation admission and
effects, and the callee and type application roles. It does not use the
result to obtain the item. Unresolved source type arguments, conflicting
complete inputs and recovery-only capacities remain unmodeled. Other channel operations are not covered here.

### Task creation invocations

`task_spawn_signature` derives `Task<T>` from a complete zero-argument job
returning `T`. `task_spawn_with_signature` also derives the context parameter
from the sole fixed job parameter. For selected calls without explicit type
arguments, a result expectation must be absent or agree with the derived
`Task<T>`. The reported task type is compared only after deriving the
signature. The invocation row adds `concurrency` to the job's closed
builtin row, with each effect included once. An incompatible context value
or a wrong value count refuses the call and adds no invocation effect.

For compact written primitive or immutable type arguments,
`task_spawn_explicit_item` and `task_spawn_with_explicit_item` use the first
argument as `T`. The latter still takes the context parameter from the job.
`task_spawn_with_explicit_context` takes the context parameter from the
second written argument instead. The job's closed row is unchanged. The
`task_explicit_signature` fixtures check only signature derivation, even if
the job would fail assignment to that signature. Separately, the checker
compares the actual job and context against those parameters; a
refused invocation contributes no effects even when both argument expressions
have types.

The comparison does not cover unresolved or noncompact written type
arguments, conflicting result contexts, incomplete jobs, nominal or open
job rows, pipelines, deferred bodies, or effects that an enclosing handler
or argument transaction can remove. It does not independently derive refusal
when an explicit `task::spawn_with` context expression has a zero divisor.
The semantic tests in `crates/veln-sema/src/tests/integer_divisor_recovery.rs`
check that the invocation is rejected and supplies no omitted return type.
The comparison does not evaluate task creation or the job.

### Task join invocations

`task_join_signature` derives the parameter and successful result item from
an observed complete `Task<T>` operand at a selected `task::join` call. The
result is `Result<T, JoinError>` and an admitted invocation contributes
`concurrency`. The surrounding result context does not choose `T`. With a
complete first argument, an extra argument fails the independent arity check
and does not add an invocation effect. Without a complete task operand, or
when an opaque runtime type identity conflicts with a source declaration,
the comparison remains unsupported. The rule checks the invocation, not
waiting, cancellation or any runtime outcome.

### Task cancellation invocations

`task_cancel_signature` accepts a selected `task::cancel` invocation's
complete `Task<T>` operand and supplies `()` with the `concurrency` effect.
The item comes from that operand, not from a result expectation or a
parameter hint. The comparison does not use a pending task type or a source
declaration that conflicts with the opaque runtime `Task` identity.

`runtime_task_join_error_is_cancelled` fixes the operand to `JoinError`,
the result to `Bool`, and the invocation row to empty. An unrelated value
or a wrong argument count refuses the call. When the operand is itself an
effectful expression, its effects belong to the operand's evaluation, not
this invocation. The certificate checks both call nodes independently.
The [signature fixtures](typing-fixtures/expressions/accepted/task-cancellation.pl)
distinguish classification from effectful cancellation. Neither rule checks
what happens to a task at runtime.

### Channel send invocations

`send_signature` derives the value parameter from the resolved `Sender<T>`
operand and fixes `Result<(), SendError>` and the `concurrency` row. For
complete two-operand calls the fixed invocation rule checks assignment of the
value to `T`, argument contexts, the retained result and the effect row of
an admitted invocation. A refused value retains no invocation effect. The
comparison does not infer an item from the result or check runtime delivery.
Unresolved or recovery-only endpoints and source declarations that share the
runtime nominal identity remain unmodeled.

### Channel sender endpoint invocations

For the selected `channel::clone` and `channel::close`, a complete
`Sender<T>` operand fixes the parameter. `sender_clone_signature` returns
that same `Sender<T>`; `sender_close_signature` returns `()`. A conflicting
result expectation does not select a different item. The invocation
certificate checks the result but does not check the enclosing result
assignment. It requires the `concurrency` row only for admitted calls;
an extra value argument refuses the invocation without adding that row.

A missing operand hint is valid: the operand supplies its type, not the
reverse. The parameter cannot independently justify completing a pending
local. A missing, incomplete or recovery-only sender, or a source
declaration that shares the opaque runtime identity, remains unmodeled.
The [certificate tests](typing-facts-tests.pl) corrupt the result item and
a refused call's effects, and the [generator](#generated-comparisons)
varies the item and argument count. Runtime channel lifetime and delivery
are outside the typing comparison.

### Channel receiver-list selection invocations

`select_many_types` uses an observed complete `List<Receiver<T>>` to obtain
`Option<{index: Int, value: T}>`, using the compiler-owned list and receiver
identities. `select_many_priority_signature` requires only that list, and
`select_many_timeout_signature` adds an `Int` timeout.
`select_many_timeout_result_signature` retains both parameters and uses
`select_many_result` to wrap the option in `Result<_, SelectError>`.
`select_many_timeout_cancellable_signature` uses the same result, requires a
`CancelToken`, and contributes `time` as well as `concurrency`.

For a selected runtime call, the certificate uses the list operand, not the
observed result or the admission flag, to select the item. It compares arity,
any emitted argument contexts, argument assignment, the retained result and
the invocation effects. An incompatibility within the assignment domain or a
wrong arity produces no invocation row. A missing list type, recovery-only argument evidence, a source declaration
sharing an opaque runtime identity or an implicit pipeline argument stays
outside this comparison. A comparable result expectation is checked by
`channel_result_assignment`; a conflicting item context is checked as a
refusal when it supplies a complete signature. Runtime selection
priority, waiting and cancellation are not modeled.

### Channel receiver-pair selection invocations

`select_signature` and `select_priority_signature` take two `Receiver<T>`
operands and return the same `Option<{index: Int, value: T}>` as list
selection. `select_timeout_signature` adds an `Int` timeout. The three
`*_result_signature` rules wrap the option in `Result<_, SelectError>`.
`select_timeout_cancellable_signature` also takes a `CancelToken` and
contributes `time` and `concurrency`; the other signatures contribute only
`concurrency`.

The selected runtime invocation's first complete receiver supplies `T`.
The checker compares the right receiver and control arguments, the retained
result and the invocation row without using the admission flag as evidence.
Different item types fail assignment between the invariant runtime
receiver types. As with the list variants, the checker
does not derive an admitted signature from a conflicting result expectation.
Source namesakes, recovery-only evidence, and implicit pipeline operands
remain outside the comparison. It does
not check priority, waiting or cancellation at runtime.

### Contextual builtin constructors

For a complete builtin `Option`, `Result` or `List` expectation,
`synth_constructor` derives the payload positions and retained singleton.
`contextual_constructor_result` checks independently synthesized payloads
against those positions and retains the same singleton.
The [constructor checker](constructor-certificates.pl) requires an observed
selection of that builtin declaration and no ordinary call decision. A
complete singleton or finite-variant expectation also supplies the base
arguments; the selected constructor supplies the resulting tag. `check_constructor_payloads` checks assignment from each
observed child to its instantiated position. A nested `Some` can supply an
`Option` payload, and a [wider record](typing-fixtures/expressions/accepted/constructor-payloads.pl)
can supply a narrower one. The [reverse assignments](typing-fixtures/expressions/rejected/constructor-payloads.pl)
require a failed body, even if recovery retains the outer tag.

For compatible payloads the checker verifies the singleton result (including
unused arguments), empty invocation effects and any recorded payload hints.
A child without a hint can supply its type by synthesis. When a `Cons` head
of type `H` supplies `List<H>` as the tail context, `cons_head_context` checks
that particular narrower hint and retains the complete expected list
argument. It is not the general admission rule for `Cons`. With a complete
`List<State>` expectation, the tail can instead receive `List<State>`; both
`List<State>` and `List<State::Closed>` tails then satisfy the expected
payload type even when the head is `Ready`. The
[base-context fixtures](typing-fixtures/expressions/accepted/constructor-payloads.pl)
cover these two assignments.

This is not a check of name resolution. Missing child types, [unknown source
variance](typing-fixtures/expressions/unmodeled/constructor-payloads.pl),
incomplete context, other owners and wrong arity remain unsupported. In
particular, checked Core can reject arity after a body has retained a
constructor type.

### Selected nullary constructors

A selected nullary name supplies the owner and tag. For a nongeneric source
ADT its declaration fixes the empty argument list; otherwise a complete
expectation of the selected ADT supplies the type arguments. The existing
`synth_source_constructor` and `synth_constructor` rules derive the retained
singleton and empty effect row without reading the observed result as input.
The assignment check at a declared tail distinguishes different owners even
when they declare the same tag. Names with ambiguous selection, unavailable
source descriptors or incomplete generic arguments remain unmodeled.

### Inferred payload constructors

`inferred_option_some` takes the `Some` operand contribution as its sole type
argument. For a singleton whose source declaration has only that variant,
`source_union` and `union_complete` make the contribution its base type; the
operand expression itself still has its singleton type. A singleton that
selects only part of a declaration contributes its refinement unchanged. In
particular, `Some` does not exhaust `Option`, so a vector of only `Some(1)`
and `Some(2)` can retain `Vec<Option<Int>::Some>` without a wider context.
`inferred_source_direct_payloads` uses a local source variant whose parameters
are each used once as a whole payload. It puts the inferred arguments in
**declaration** order, not payload order. For an observation with no expected
result or operand type, the [checker](constructor-certificates.pl) derives the
singleton from the selected declaration and the synthesized operand types.
`target_selected_variant` checks the terminal variant name without resolving
its qualifier. There is no standalone callable type for the target syntax.

For a selected nongeneric source variant, the resolved declaration already
fixes the base type and all payload types. `synth_source_constructor` and
`check_source_constructor` compare those payloads without a result
expectation. For example, `let x = Packet::Frame(1)` has type
`Packet::Frame` when `Frame` declares an `Int` payload; `Frame(false)` fails
that payload check. A recovered singleton does not make the payload valid.
The certificate does not check whether a read of a refused initializer in
one payload invalidates a tentative local completion in another. The
[private inference rules](../types.md#inference-rules) specify that boundary.

These same rules also check a monomorphic source-less nominal constructor
from its occurrence's `runtime_constructor` declaration. A source declaration
with the same displayed name supplies no evidence for that occurrence.
This comparison includes selected nullary names; it does not check the
constructor's runtime representation or load missing declarations.

A selected prelude constructor alias can have a different identity from its
registered terminal source declaration. The certificate checks the named
variant at that terminal and uses the selected exposure for closed nominal
payload types. Scalar payloads can be read directly at the terminal. The
result and target keep the selected alias identity. Missing terminals or
non-closed payloads are outside this comparison.


The certificate does not infer from partial context, repeated or nested
parameters, or an unavailable declaration. It neither checks constructor
arity after body checking nor treats an incomplete instance as a refused
invocation. In a failed body the generic context-free checker uses only scalar local
or literal operands and reports an absent result separately.

`projected_option_some` also checks a committed `Some` under an aggregate
projection for a complete `Option<E>`. The payload must be independently
assignable to `E`; the derived `Some` instance retains `E`, just as in a
written `Option<E>` context. The certificate compares the optional
payload hint, the derived singleton and the empty invocation row. An
uncommitted payload or one outside this comparison does not yield a checked
constructor result.

### Schema operation certificates

The [schema operation rules](../source-surface.md#schema-operations) consume
the selected, eligible schema's record shape, not a synthesized expression
result. `schema_binary_decode`, `schema_binary_encode`, `schema_neutral_encode`
and `schema_validate_refined` produce the documented operand contexts and
wrapped results. `schema_checked_operands` checks argument assignment. A
refused operand does not remove the result type from the observation. The
checker compares these independently, including the variant refinements in
the successful validation type. An erased input is not also the refined
result. Schema declaration eligibility, unresolved targets, validation
predicate evaluation and operand effects are not checked here. Failed bodies
are checked only with independently readable literal or local operands.

For an unsupported operation, an observed eligible signature takes precedence
and reports `rules / schema_operand_domain`. Without that signature, the
same operation's retained failure reports `selection` with a distinct reason
for unresolved, ambiguous, private, and wrong-kind targets, or
`rules / schema_helper_eligibility` for a selected declaration without the
requested helper. Without either observation the reason remains
`facts / schema_declaration`. A selection failure can depend on which project
inputs the oracle loaded, so the `selection` rows remain open rather than
claiming scope exclusions. These rows do not change the expression counts.

### Selected one-shot schema helpers

`schema_callable(Id,Identity,Direction,Format,Record)` supplies the selected
helper's schema identity, direction, format, and record. For decode, the
record is the declaration's successful result type; for encode, it is the
declaration's parameter. Neither record is taken from the call's hint,
operand observation, or result observation. An ordinary same-prefixed
function does not supply this fact.

`schema_decode_binary_helper` expects one `ByteView`; the
`schema_decode_neutral_helper` rule expects the record itself. Both produce
`Result<Record, String>`. `schema_binary_encode` expects the generated record
and returns `Result<ByteChunk, EncodeError>`. `schema_neutral_encode` expects
the generated record and returns `Result<Record, String>`. All four have no
invocation effects. The ordinary call comparison checks the parameters,
result, admission and row; `target_schema_callable` checks the selected
named target role. This comparison does not check codec execution, schema
eligibility, or generation of the declaration's record.

### Selected schema step decoder calls

For a selected generated binary step decoder, `schema_callable` uses
`step,binary` and supplies the record from the declaration's `DecodeStep`
payload. A same-prefixed ordinary function does not supply this fact.
`schema_binary_decode` derives the two ordered contexts `ByteView` and
`ByteOffset` and the `DecodeStep<Record>` result. The direct-call checker
compares the result, argument contexts, admission, and empty invocation row,
including refusals with independently comparable operand types. It leaves
schema eligibility and decoding behavior outside this comparison.

### Selected schema refinement validator calls

For a selected generated format-neutral refinement validator,
`schema_callable` uses `validate,neutral,refined_validate(Erased,Refined)`.
`Erased` is the declaration's first parameter, and `Refined` is its
successful result payload; both must be complete record shapes.
`schema_validate_refined` derives the ordered contexts `Erased` and
`ByteOffset` and the result `Result<Refined, DecodeError>`. The direct-call
comparison checks admission, the retained contexts and result, and the empty
invocation row. This comparison does not prove that the validator was
eligible to be generated or evaluate its predicates.

### Contextual local constructors

For a complete local source ADT expectation, `synth_source_constructor`
derives the singleton and the ordered [payload types](#pattern-bindings).
Even a nullary variant must retain all expected arguments.
`check_source_constructor` checks assignment to every position. As with
[builtin constructors](#contextual-builtin-constructors), compatible
children require a pure construction and consistent hints. Incompatible
payloads require a failed body, even when the outer tag was retained.

The selected declaration supplies the owner and tag, independently of the
expected or observed result. This permits a qualified path through a module
alias. The complete base or refined expectation supplies type arguments
only when its owner matches that declaration. Ordinary call decisions and
function references do not identify constructors. Missing declarations,
wrong arity and unknown variance remain unsupported. For a nongeneric outer
type, the declaration fixes each payload type. The checker uses the
[declaration-derived variance](#source-variance) of any generic types
inside that payload to compare unequal arguments. For generic outer types
all payloads must have hints, and those comparisons still use the bounded
assignment fragment. A sibling in an inferred aggregate can provide
partial context while leaving a complete payload to infer a more specific
argument. Such a hint alone does not fix the entire instance.

### Contextual compiler-provided nominal constructors

For a selected compiler-provided generic constructor, a complete expectation
of the selected nominal type supplies one argument per declared parameter.
The [payload template](#versioned-typing-facts) supplies the ordered, unsubstituted
payload types. `synth_source_constructor` derives the singleton and
`check_source_constructor` checks assignment to each instantiated position.
For example, a `DecodeStep<Int>` expectation fixes the first payload of
`Decoded` to `Int` and leaves the second fixed at `ByteCount`. For `NeedMore`,
that same expectation fixes the retained result argument even though the
payload is always `DecodeReadiness`.

The checker compares the retained singleton, including unused arguments,
and the empty invocation row on compatible payloads. It compares the recorded
payload contexts and requires a failed body for independently incompatible
payloads. A missing or different-owner expectation, missing payload context,
or unsupported payload compatibility leaves the instance unmodeled. The
observed result does not supply type arguments, and the template alone does
not establish variance or a complete variant universe.

### Published module value reads

`synth_module_value` derives the unrefined read's type from the selected
value's published annotation, with no invocation effects. The certificate
uses the full declaration identity rather than matching spelling or using the
read's context. It does not infer availability from a copy of the initializer,
or check assignment against an enclosing expression. Missing synthesis stays
unobserved; refined module-root paths and references in initializer trees
remain outside this fragment.

### Function value selection

The [value checker](function-values.pl) matches a `reference` to its
selected local or imported declaration by ID, not by name. For nongeneric
signatures with closed effects, `synth_reference` requires the full declared
function type. This covers completed bodies and standalone expression or
single-binding initializer roots in failed bodies, outside deferred scopes.
An enclosing failure alone does not make a reference incompatible: at a
return root whose context matches the declared result, the checker compares
assignment separately. A local annotation does not supply a separately
resolved target type in this comparison. The reference
itself is pure, even if invocation requires effects. A final `...Int`
remains a variadic element, not a fixed `Int` or its body binding `List<Int>`.
For a committed
ordinary [generic value](../types.md#generic-declarations-as-monomorphic-function-values)
with fixed arity, `select_reference` substitutes the ordinary arguments
simultaneously throughout the parameters and result, preserving closed
invocation rows. For `pick<A, B>(x: B, y: A) -> B` selected at
`fn(Int, Bool) -> Int`, the argument sequence must be `Bool, Int` even
though `B` occurs first. The observed callable and the committed instance
must both match the substitution exactly. `compatible_reference` separately
requires assignment from that instance to the expected callable. For example,
a pure instance can fill a [context permitting `fs`](typing-fixtures/expressions/accepted/compatible-selections.pl)
but does not acquire `fs`. The [reverse assignment](typing-fixtures/expressions/rejected/compatible-selections.pl)
fails. When the argument or result comparison changes source ADT type
arguments, the checker applies [declaration-derived variance](#source-variance)
in the assignment direction for that position. When the comparison needs [unknown source variance](typing-fixtures/expressions/unmodeled/compatible-selections.pl),
it remains unsupported, as do absent signatures, unsupported templates,
open effects and recovery bodies with provisional effects.
See the [selection fixtures](typing-fixtures/expressions/accepted/references.pl).

### Contextual prelude helpers

For `helper(CalleeId,Name)` selections, `synth_fixed_helper` projects the
[fixed signatures](../prelude-helpers.md#helper-signatures) listed by the
`fixed_helper` rules. With exact argument types, the [helper checker](fixed-helpers.pl)
compares every child context in order, the entire return type and the empty
invocation row. Effects of evaluating arguments do not belong to this row.
[`helper_string_split_once` and `helper_string_parse_int`](../prelude-helpers.md#helper-signatures)
check the selected text helpers' `Option` record payload and `Result` arguments,
respectively. [`helper_byte_integer_read` and `helper_byte_integer_write`](../prelude-helpers.md#helper-signatures)
cover the documented endian and width names. The read result has `Int`, the write
result has `ByteChunk`, and both have `String` as their error type. When a
source declaration uses the same observed nominal token as a fixed helper
signature, the checker does not equate the two by name. A missing result is not a pass;
other arities, nonexact contributions and unknown selections are unsupported.
This checks the chosen signature, not shadowing or prelude implementation.
For example, the [length alias fixtures](typing-fixtures/expressions/accepted/helpers.pl)
require `ByteChunk` for `byte_chunk_len` and `ByteView` for `byte_view_len`.
Both return `ByteCount`, [not `Int`](typing-fixtures/expressions/rejected/helpers.pl).
Exercising an alias as a fixture does not imply that an observed call
retains the alias rather than the resolved target.

`synth_query` checks `vec_len`, `vec_is_empty`, `list_is_empty` and
`dict_contains` from ground child types. The first three supply no item
context. Membership requires the exact dictionary and key contexts, using
the key position rather than the value position. A scalar query result
cannot establish an unobserved item type; this check does not reconstruct
pending bindings or certify nonexact key conversions.

For an ordinary `prelude` decision, `generic_helper(Name,Arguments,Params,Result)`
models the 31 generic collection, option and result [signatures](../prelude-helpers.md#helper-signatures).
`Arguments` follows declaration order. For example, `scheme_result_map` takes
`A, B, E` even though `Result<A, E>` mentions `E` before `B`. Substitution
also reaches the callback type. The [instance checker](#committed-generic-instances)
compares both results, argument contexts and admission with an empty invocation
row. Each inferred binder needs an exact witness: for `scheme_list_nil` only
an expected list can supply one. A committed instance alone is insufficient.
See the [helper fixtures](typing-fixtures/expressions/accepted/generic-helpers.pl).

### Record initializers

Given distinct resolved labels and complete child types, `synth_record`
constructs the record by name. With a record expectation,
`check_record` and `required_next` demand every expected label with a
compatible value. Extra labels are permitted. For example,
[these fixtures](typing-fixtures/expressions/rejected/records.pl) distinguish
`{y: 0}` from `{x: Int}` despite their equal width.

The checker compares the expected type of every supplied child by label,
then checks the projected result on success. An incompatible shape counts
as `invalid_record` only in a failed body. Neither that status nor a missing
result certifies the recovery type. Empty literals (potential dictionaries),
duplicate labels and parser recovery labels are not checked here.

`assign_record` applies the same `required_fields` comparison to complete
records at [direct calls](#direct-calls) and recursively to nested fields.
For example, `{item: {x: Int, y: Bool}}` can supply `{item: {x: Int}}`;
`{item: {y: Int}}` cannot. A missing required field is a failed comparison,
not a reason to skip the record. Shared fields can use exact identity,
scalar assignment, record width or the modeled variant comparisons. An
unsupported comparison at a shared field leaves the record
[unmodeled](typing-fixtures/expressions/unmodeled/records.pl).

## Record field selection

For an anonymous record base, `synth_field` uses `field_here` and
`field_later` to select a unique label. The result must preserve the field
monotype and have no direct effects. For example, selecting `b` from
`{a: String, b: Int}` synthesizes `Int` independently of the surrounding
expectation. See the [field fixtures](typing-fixtures/expressions/accepted/fields.pl).

The [certificate](record-certificates.pl) requires one base node in the same
function. A missing label with no result counts as `absent_field` only in a
failed body. A present label with no result counts as missing, not as a
confirmed rejection. Nominal and incomplete base types stay unmodeled. ADT fields
inside match arms require an additional stability check: a path refinement
can change the selected type without changing the record. For a path rooted
in a call, pipeline or record expression, `arm_temporary_field` preserves the
selected field's type even if another evaluation of that expression is the
scrutinee. A name without a known binding is not treated as a temporary.
For paths with a known local declaration root, the same `arm_unchanged_*` rules apply when
none of the enclosing arms match that root. In a successful body,
`arm_field_diverges` and `arm_field_descends` also preserve a field when all
matched paths sharing that root diverge from the read at a label. Matching
`r.entry.left` does not narrow `r.entry.right`; sharing a root, or having
only an equal path or prefix, does not prove that two places are disjoint.
Any unknown enclosing place blocks this comparison. In a completed body,
`arm_*_constructor` narrows a read of the same ordered field path when the
arm has one resolved constructor with irrefutable payloads of the correct
arity and no enclosing arm matches its root. Root aliases share the path.
The checker follows up to eight field steps. An inner constructor match can
start from the unrefined field type if its path is disjoint from every earlier
place of the same root. Within a final catch-all of a direct written parameter
path, the `arm_residual_variants` result can instead seed an inner constructor
match of that exact path, its catch-all binding, or a transparent local alias
of that binding. The comparison reconstructs the outer feasible domain from
the written parameter and the preceding constructors, not from the inner
scrutinee or read. It does not yet compose arbitrary chains of same-path
matches or follow module roots.

## Recovered parameter context

When the outer call retains a decision and a two-binder declaration has one
bare parameter, read just the corresponding written primitive substitution.
A nested explicit joint identity producing a different primitive cannot
meet that expectation. `recover_parameter` requires the retained context,
recovery evidence at the consumer and empty invocation rows at both calls.
Neither application may commit. The inner argument still has its own context
and admission. In
`examples/specification/check/generic-joint-public-unresolved-consumer-json/case.toml`,
`String` reaches the inner `Int` call and `fs` survives on the evaluated
argument. [Leaking either invocation effect](typing-fixtures/expressions/rejected/ordered.pl)
fails this check. This is an additional obligation, not a full certificate
for either expression or a proof that another written name is unresolved.
An early exit with no outer decision does not supply this premise.

## Explicit argument refusal without an instance

A full written ordinary type list can fix one parameter independently of
uncommitted choices elsewhere. Apply ordered substitution (`instance_first`
and `instance_later`) to that parameter, then require an incompatible,
independently typed argument:
a scalar literal or a written scalar parameter read with the same type.
The declaration must fix arity and the selected callee must belong to the
application. A different parameter can still contain an open callback row.
Compare the rejection of this invocation and the absence of invocation
effects; the recovered expression type is not a checked instance. A missing
instance, unresolved type argument or failed enclosing body alone establishes
no refusal. Other refusal causes remain outside this comparison.

## Explicit generic value arity

A selected fixed-arity source function and a complete written ordinary type
list in the compact immutable fragment supply the inputs. Strip one supplied
value argument and one formal parameter per `fixed_call_argument_prefix` step.
If only parameters remain, `fixed_call_missing_argument` rejects the invocation;
if only arguments remain, `fixed_call_extra_argument` rejects it. Reaching the
end of both lists proves no refusal. For example, given
`relay<T, effect E>(f: fn(T) -> T effects [...E], value: T) -> T effects [...E]`,
`relay<Int>(traced)` and `relay<Int>(traced, 1, 2)` both fail this comparison.
It does not require reading the callback type or solving `E`.

The certificate requires false arity and admission flags and no committed
instance, synthesized result or invocation effects. Effects of separately
checked argument expressions remain their own observations. The comparison
neither proves rejection from a missing instance nor checks the type or effect
of an argument it skipped. Variadic declarations, omitted ordinary lists and
written arguments outside the compact fragment are not checked by this rule.
The [certificate fixtures](typing-facts-tests.pl) corrupt each checked output;
the [generator](#generated-comparisons) compares shorter, longer and matching
lists against the same callback signature.

## Refusal in an argument block

For a selected fixed-arity generic call with a complete written ordinary
list in the compact immutable fragment, a rejected direct non-tail line of
an ordinary `begin` argument rules out admission. The line may be a statement
or an initializer. For example, `let value = 2 % (1 - 1)` rejects the argument
even if the block's last expression is `1` and the parameter is `Int`.
The operator witness requires an `Int` literal on the left. On the right
it checks a literal shift count or a constant integer divisor against the
corresponding [value rule](#operator-results). It does not use the operation's
recovered type as evidence.

An unresolved or ambiguous name used directly as a value or ordinary call
also establishes refusal if name resolution records the failure at that exact
use. For a call or explicit type application, the certificate follows the
callee and application edges. It requires the matching lookup namespace and
no selected declaration. A selected declaration, a failure elsewhere in the
block, or absence of a synthesized type is not this input. For example, an
ambiguous `Same(2)` on a non-tail line refuses the enclosing argument, but
`Left::Same(2)` with a selected constructor does not. The lookup itself is
still outside the typing model; this checks the enclosing call's admission
relative to the resolver outcome.

A `let` line can also fail because the ordinary type-argument count in its
own written annotation is wrong. For example, `let _: Vec<Int, String> = [1]`
refuses the argument even though the binding is discarded. The comparison
accepts only an unqualified `Option`, `List`, `Vec`, `Result`, or `Dict` head
with no arguments or a flat list of primitive arguments. It uses
`fixed_call_missing_argument`, `fixed_call_extra_argument`, and
`fixed_call_argument_prefix` to compare that list with the constructor's
fixed parameter list. The annotation belongs to that exact initializer;
its inferred type and recovered context are not inputs. A matching count
alone does not prove admission.

`refuse_argument_statement` requires a later line, and
`refuse_argument_prefix` skips earlier unexamined lines. The certificate
checks the refusal of the exact argument and call and the absence of a
committed instance and invocation effects. It does not use the observed
block result to prove rejection or compare a recovered result. Effects of
independent evaluated expressions in the argument are not invocation
effects of the rejected call. Pipeline calls, deferred lines, nested
carriers, and blocks with more than 32 expression lines are outside this
comparison.

## Committed generic instances

For a fixed-arity ordinary generic call, pair the committed arguments with
binders in declaration order. Each name must select one rigid identity in
the signature. `instance_first` and `instance_later` replace that identity
without recursively substituting in the replacement. `instance_adt` descends
through nominal arguments. `instance_record` and `instance_field` substitute
each field type without adding, dropping or renaming labels. For example,
substituting `<Bool, Int>` for `<A, B>` in `{a: B, b: A}` gives
`{a: Int, b: Bool}` regardless of the order of fields in the supplied value.
This checks substitution, not width conversion. `instance_callback` substitutes fixed callback
parameters and results, preserving the closed builtin row. For example,
`pick<A, B>(x: B, y: A) -> B` with `<Bool, Int>` takes `Int` then `Bool`
and returns `Int`. See the [simultaneous substitutions](typing-fixtures/expressions/accepted/ordered.pl).

Check the instance result and the call result separately. Each explicit
argument built from primitives, `Vec`, `List`, `Option`, `Dict` and `Result`
must equal the corresponding written type, recursively and in order. For
example, changing only `List<Bool>` to `Vec<Bool>` inside a dictionary
[invalidates the instance](typing-facts-tests.pl), even if its reported
result agrees with its reported arguments. For other accepted closed written
arguments, `resolved_type_arguments(Apply,Types)` supplies the caller's
canonical annotations in written order, independently of `instance`. This
supports source identities, structural records and function types with closed
builtin rows, including when a selected alias names the callee. An unresolved
annotation cannot supply this fact. Nested invocation rows in arguments do
not become effects of the outer call. For inferred applications, allow absent argument contexts but require an exact accepted
argument or matching expected result involving **each** binder before counting
admission. A matching argument for `A` alone does not justify `B`. The check
does not decide whether a wider solution should have been preferred. Unused
or ambiguous binders, enclosing rigid arguments, nominal or open effect labels,
and missing instances remain outside this judgement.

### Closed callback rows

With a single declaration-bound effect variable, use `callback_last` and
`callback_more` to check the least committed solution. For each supplied
callback with that variable in its outer row, subtract **its own** fixed
labels. Union the remaining lower bounds, then substitute into callback
and invocation rows separately before ordinary argument checks. For example,
`stdio` supplied against `[stdio, ...E]` contributes nothing to `E`; the
invocation can still require `stdio`. The [positive](typing-fixtures/expressions/accepted/callback-rows.pl)
and [negative](typing-fixtures/expressions/rejected/callback-rows.pl) masks
use `builtin_labels` order in [type terms](type-terms.pl).

An explicit ordinary application records the solution under the synthetic
`$explicit_call_row` key. A row-only application uses the declaration binder.
A callback need not have a separately recorded expectation. When the binder
occurs in neither the parameters nor the result, `callback_empty` derives the
empty solution from the declaration alone. Fixed invocation labels still apply,
whether or not the invocation row mentions the binder. A missing observation
of a parameter that could constrain the row does not justify this rule.
The comparison still requires closed builtin rows; nested bounds, open
callback inputs, unresolved labels and result-only substitutions are outside it.

### Fixed calls inside a resolved handler body

For a fixed declaration with a closed nominal row, the invocation judgement
uses that full row before lexical discharge. At an occurrence in a resolved,
admitted handler body, the comparison uses `residual` (`residual_empty`,
`residual_covered`, and `residual_needed`) to remove only the selected
handled labels. It traverses nested bodies, blocks, conditional branches and
the scrutinee and arm bodies of a `match`. It does not establish a row for
the whole `match`, or cross deferred statements, construction arguments or
call/operation argument transactions. It requires a successfully checked enclosing body for the
masked comparison. Handler-declaration effects and construction effects do
not appear on the invocation node; they belong to the enclosing application
and its argument nodes. An unavailable handler selection does not establish
an empty mask.

## Effect operation calls

`synth_perform` checks an already resolved operation's arity and argument
types. `perform_result` supplies the declared result and the operation's
nominal effect even when an isolated argument list is refused. The checker
compares that row directly outside enclosing handler and invocation contexts.
Inside the [resolved handled body](#fixed-calls-inside-a-resolved-handler-body)
of a successfully checked function or clause, it uses the same selected mask
and `residual_empty`, `residual_covered`, and `residual_needed` to compare the
operation's retained contribution. For an operation that is itself a
construction argument in a successfully checked body, every entry must have
an admitted selection and the ordered argument IDs must agree with the
handler's child list. The removed labels are those from enclosing handled
bodies and strictly earlier entries of the same application, not from the
current or later entries.

In a successfully checked body outside a handler, an ordinary selected call
with matching arity, admitted invocation and ordered accepted argument IDs
preserves the operation's nominal contribution in those arguments. The
comparison follows those arguments through `begin`, branch bodies, `if`,
`match` and further admitted calls with the same evidence. It does not cross
into the call target, a pipeline, a rejected invocation or a handler. In a
short or block `defer` outside these boundaries, the comparison also checks
an operation that is an immediate accepted argument of an ordinary selected
call with matching arity in a successfully checked body. It compares the
operation's retained label, not cleanup timing, and does not follow this
argument path into deeper expressions in the deferred computation. More
complex construction expressions and incomplete operation
signatures remain unsupported. `operation_selection_failure(Node,Reason)`
records a final lookup error at that exact `perform` expression in the
loaded checking context. Without `performed` at the same node, coverage
reports `selection` with `unknown_effect_target`, `unknown_effect_operation`
or `private_effect_target`; without either fact it reports `facts / operation_signature`.
These reasons do not prove that the loaded project is complete and do not
count as a refused operation judgment. An operation selected before an
argument refusal still has `performed`, not a selection failure. Within one
source, repeated `performed` observations for the same resolved effect and
operation name must agree on the declared parameter and result types, even
when the arguments have different admission outcomes. A conflicting signature
invalidates the certificate. Operations on
different effects do not share a signature just because their names match.
Runtime dispatch is not proved by this check.

## Ordered handler applications

`handler_context_arguments` compares each selected entry's fixed context
parameter types with its construction arguments, including wrong arity and
incompatible types. `handle_preserves_result` preserves the independently
derived body type. `handler_row_entry` removes the selected nominal effect
from the inner row before adding this entry's argument and declaration
rows. `handler_row_body` starts the fold at the body. The
[static effect calculation](../effects.md#ordered-handler-applications) uses
an empty mask and declaration row when a divisor refusal affects a supplied
declared input. For ordinary arity or type errors, including a divisor refusal
confined to a surplus argument, it uses the resolved declaration for recovery
without admitting the entry.
Entry order is written outermost-first. The finite mask columns are local to
each comparison and use the already resolved effect identities.

If a handle expression is unsupported and lacks a selected description for
at least one position, its first recorded lookup failure for an unselected
position reports `unresolved_handler_target`, `private_handler_companion_target`,
or `quarantined_handler_import` under `selection`. Without such evidence the
unavailable description remains `facts / handler_declaration`. This reports
lookup in the observed context, not whether the project is complete or
whether the expression should be rejected. No such row counts as checked.

The certificate derives closed rows for supported subtrees of literals,
resolved fixed named calls, admitted operations, and nested handle
expressions with complete entries. `synth_source_constructor` supplies
an empty row and a singleton type for a nullary constructor selected from
a nongeneric source declaration. This works in a handler's context arguments
and in its body; the occurrence's expected type and observed result do not
supply the constructor's owner or type arguments. In a successfully checked body,
`synth_local` supplies the type and empty row of a written non-variadic
parameter read from its exact declaration key. The handler comparison
does not use this case in match arms or deferred computations. A bounded
`begin` block can compose these
subtrees: `handler_block_union` combines the effects of each direct or deferred
line, `handler_block_result` preserves a final expression's type, and
`handler_block_statement` or `handler_block_empty` selects `()` for a final
statement or an empty block. In a successfully checked body outside a match
arm or deferred computation, `synth_local` can read a simple unannotated
block binding using the type independently derived for its initializer.
The binding is visible by key only to subsequent lines in that block and
their subexpressions, not to sibling blocks or outer scopes. Its read adds
no effects; effects of evaluating the initializer remain on its own line.
The same read can use an earlier unannotated root of the enclosing function
body initialized by a modeled literal, a selected nongeneric nullary source
variant, or an ordinary nullary call with a written monomorphic result. The
certificate derives the initializer type and compares it with the observation
before recording the binding by key. Effects on those earlier roots remain
outside the application. The block is bounded to 32 expression roots and 16 distinct labels. `handler_conditional` joins an explicit
`if`/`else` with one Boolean condition and combines the effects of the
condition and both branches; it applies when those subtrees and their join
are independently modeled, with no expected type or one equal to both
branch types. The checker compares the resulting type and the union of final
per-node effects for the checked application. Inside a resolved handled body,
`residual_empty`, `residual_covered` and `residual_needed` apply the enclosing
selected mask after deriving the inner application's own row. Inside an
accepted ordinary call argument outside handlers, the comparison keeps the
inner row. These enclosing contexts require a successfully checked body and
exclude deferred computations.

For a modeled refused construction, the local certificate compares the
retained row independently of the recovery result type. It can derive a
divisor refusal in an integer expression, including in a supported block
or conditional with an independent result. It pairs arguments with declared
parameters when selecting the mask and declaration row from derived refusals.
It does not use the observed construction decision for that selection. A
type or arity error without a required divisor refusal still uses the resolved
declaration for the mask and declaration row. Unsupported subtrees do not
count as checked.

The [generated comparison](#generated-comparisons) checks per-node residual
rows and an enclosing private function's inferred row without supplying a
written effect row. A mutation that drops a retained effect must fail the row
comparison. The generated controls cover argument evaluation, application
order, and a handler declaration that contributes an effect even with a pure
handled body. A wrong-arity comparison puts a refused divisor in a surplus
argument. It checks that the entry stays refused, the mask and declaration
row remain in use, and the surplus argument's effect is retained. Separate
generated comparisons check local completion and entry
admission when a refused construction has a nested argument with a shared
local. The generator also checks `task::spawn_with(job, 1)` and
`channel::recv(input)` as inferred construction arguments with written
callback and receiver types. These signature comparisons do not extend the
local row certificate to arbitrary compiler-known calls.

A call through an [annotated local callable with a refused initializer](#constant-integer-divisors)
has a separate admission check. That check does not derive the retained row.
The operation certificate does not derive divisor refusal through a block
with an independent tail or from a refused branch. Complex combinations of
these shapes, pipelines, and rejected invocations remain outside the handler
row comparison. It also does not reconstruct inferred sibling bounds or the
lexical local completions that can retain
[argument effects during refusal](../effects.md#refused-effect-arguments).
This includes a surplus argument that uses a completion from an earlier
construction argument when a required input is refused. The semantic tests in
`crates/veln-sema/src/tests/integer_divisor_recovery/handler_arity_completion.rs`
exercise that combination outside the row certificate. These checks do not
model execution or clause dispatch.

## Hole context and recovery

`hole_required` checks a hole's retained context, not whether it provides a
value or can execute. `hole_discarded` checks the absence of a context in a
discarded expression. The comparison uses a function's declared tail result,
a supported written local annotation or a non-final function-body position.
It also projects a selected fixed, written parameter onto its call argument,
even if that argument is locally refused. A written enclosing type can pass
through conditional results and block tails, then through a selected ADT
constructor payload or a labeled record field. For example, a function
returning `Option<{value: Int}>` can return `Some({value: _})` from a `match`
arm, and the hole's expected and retained types must both be `Int`. A hole
in a condition receives `Bool`; a branch tail in an `if` with no final
`else` receives `()`. A bare hole before a block's final line has no result
expectation. If an explicit `if`/`else` or `match` has no enclosing expected type, the
first result has no sibling context. A single earlier primitive literal
supplies its independently derived type. A selected nongeneric nullary
source variant supplies no expectation because its result is a root
refinement. This check applies when the whole conditional result is discarded
or initializes a simple unannotated function-body binding with no reads.
Other result prefixes and reads that may complete an initializer remain
unchecked.
These projections do not use the compiler's observed hole type or the
synthesized type of any enclosing expression. Generic and indirect call
arguments, inferred branch contexts, and failed bodies remain unmodeled.

A parser-inserted `missing` expression is a recovery artifact with no required
synthesized type. The report retains it in the expression denominator and
counts it as `outside / recovery_result`, not as a successful check. An
ordinary expression without an observed type is not excluded on that basis.

An unsupported name, explicit application, call, or pipeline can be reported
as `outside / unresolved_selection` or `outside / ambiguous_selection`.
The resolver must have diagnosed that exact use in the value or invocation
namespace, and neither the use nor its target may have an observed selection.
For a call the report follows the core callee, including the name under a
written type application; for a pipeline it follows that call on the right.
An argument error does not transfer to the callee, and a missing declaration
fact without a diagnostic remains a gap. This accounts only for that source
observation in its loaded context: additional project inputs can change the
resolver outcome. These rows remain unsupported and in the denominator.

A selected effect operation with an explicitly quarantined declaration
signature has no ground signature for the certificate. A handle expression
has the same recovery boundary when every entry has either a complete
selected signature or such a quarantined declaration, with at least one
quarantined position lacking a complete signature. The report counts these
unsupported expressions as `outside / quarantined_effect_signature`, without
removing them from the denominator. An unavailable type with no recorded
quarantine stays a fact gap. An unrelated declaration error, a failure to
select a target, or refused arguments to a complete selected signature do
not establish this boundary.

A propagation expression with no synthesized type is reported under the same
selection boundary when its direct operand is a call with no synthesized type
and that call meets the preceding diagnostic and selection conditions. The
call must belong to the same observed body. Neither an unrelated error nor a
failure in a selected call's argument proves the boundary. The propagation
row remains `missing`; the report does not infer a recovery type.

## Operator results

Given completed operand types, `operator(Op, Operands, Hint, Result)`
checks the result without consulting the compiler's chosen operand parameter
types. `op_arithmetic`, `op_negate`, and `op_ordering` use the
`same_numeric_operands` premise: one or two operands of a single numeric type.
Addition, subtraction, multiplication, division, and negation return that
type. Ordering produces Bool. A result expectation does not change any of
these results. The Boolean and integer families require their stated operand
types. Equality returns Bool only when the `equality_operands` premise holds.

The separate `equality_operands` judgment compares resolved operand shapes.
Refinement tags do not constrain the common shape, but nominal declaration
identities must match. Matching record labels and covariant type arguments
allow the same refinement widening recursively; other arguments must match
exactly. A function type is not a top-level equality operand. This judgment
can be tested independently of operator result checking.

This comparison checks the result on completed operands.
When complete operand types have no derivation, the checker counts a refusal
only if a child has a matching `refused_operator_operand` fact and the body
failed. It does not compare the recovered result of that operator. A refusal
fact on derivable operands is a disagreement, not a reason to skip them. An
enclosing failure without a specific operand refusal cannot establish that
the operator was refused. Generated controls exercise both admission and
refusal of standalone operators, and check the corresponding facts.

The `op_arithmetic_context_refusal` and `op_ordering_context_refusal`
checks also cover an omitted direct call with one written parameter and result
sharing the same bare type binder. An `Int` literal or a call to a selected
nullary declaration with a written, monomorphic `Int` result supplies the
incompatible argument. The independently fixed `Float` peer can be on either
side. It can be a literal, a call to a selected declaration with a written
monomorphic `Float` result, or negation or arithmetic of fixed `Float`
operands. The comparison also follows block and branch tails and both results
of a two-way conditional, up to eight expression nodes deep. A last statement
that binds a local or registers a deferred computation is not a result.

The checker derives the peer shape without reading its observed expectation,
result or call admission. A selected monomorphic result stays fixed even if
its invocation fails. The shape neither admits that invocation nor checks a
block's statements or a conditional's condition. The certificate compares the
omitted call and argument refusal, absence of a committed instance and call
effects, and the call's `Float` expectation. It counts a refusal at the
operator without checking its recovered result type. Peers that require local
completion or an inferred generic instance still need independent witnesses.

For a typed `Int` shift count, `op_shift_left_literal`,
`op_shift_right_literal`, and `op_shift_right_logical_literal` admit literal
counts in `0..63`. The comparison uses the observed integer token and
interprets one literal negation. A computed count remains in the type-only
comparison; an invalid literal needs its specific diagnostic at the right
operand to count as refused. Missing token evidence does not certify literal
admission.

### Constant integer divisors

For `Divide` and `Remainder` with completed `Int` operands, the model checks
`divisor_admission(Op, Expr)` or `divisor_refusal(Op, Expr)` separately from
`operator`. `constant_int(Expr, Value)` evaluates the divisor from lexical
integer tokens, prefix operators, and binary operator structure. Parentheses
do not change the expression term. Its arithmetic follows the
[executable integer rules](../types.md#executable-integer-evaluation), including
signed 64-bit wrapping. A dynamic expression, division or remainder by zero,
or invalid shift inside the divisor has no constant value. Missing evidence
for a required node, child link, or integer token leaves the comparison
unsupported; it does not certify an expression with no constant value.

`divisor_zero` refuses a divisor whose constant value is zero.
`divisor_nonzero` admits a nonzero constant, and `divisor_no_value` admits a
divisor with no constant value. Admission here means only that the zero-divisor
check does not reject the enclosing operator. Each nested operation is checked
separately. A source certificate shares the model evaluation for each node
within that source, passing only a value or status to the parent proof. This
keeps nested checks from proving the same operand tree repeatedly. For
example, `x / (1 / (1 - 1))` supplies a refusal witness for the
inner division, not the outer one. A refusal needs a matching `refused_divisor`
fact at the right operand in a failed body. Neither a recovered `Int` nor an
unrelated failure certifies refusal. When the divisor evaluates to zero and
there is no matching observation, lack of independent `Int` operand evidence
leaves the enclosing divisor check unsupported. An operand type refusal is not
replaced by a missing-divisor error. For example, `(true + 1) % (1 - 1)` can
count the `+` as refused without counting the `%` as refused. If independent
evidence establishes both operands as `Int`, a missing observation fails the
comparison even without reported operand types. A reported non-`Int` operand
is not overridden by this check. Requiring the observation does not synthesize
operand or result types or count an otherwise unsupported operator result as
checked.

The checker also validates each present `refused_divisor` observation
separately from result derivation. The observation must name the right operand
of the matching operator in a failed function body or handler clause. Module
initializers do not supply executable divisor observations.
The owner failure is required even when operand type facts are missing. An
operand type refusal on the same operator contradicts divisor refusal even
when operand types are missing. A divisor proved nonzero or without a constant
value also disproves the observation. `Float` division does not use the divisor
judgement, and predicate arithmetic is outside this comparison.

The operand proof follows the selected path from the expression to its type
inputs. A field read adds a field step. An unannotated `let` or `match` binding
follows its resolved binding key to the initializer or scrutinee, with the
steps contributed by its pattern. An expression block follows its tail. A
record literal follows only the selected field. If a label is duplicated, the
proof uses the first occurrence for recovery; it does not admit the record.
A later field cannot establish or hide the first field's `Int` evidence.

Within one source, the certificate reuses written type information keyed by
resolved declaration, not by a name's spelling or by the type reported for
an expression. It indexes record labels so that field selection, callable
result lookup and whole-pattern checking can follow child types without
redecoding the enclosing record. Each pipeline or effect operation must first
supply its own valid target selection. Pipelines then share the written return
view by declaration ID. `perform` expressions with a
[consistent selected signature](#effect-operation-calls) share the view by
resolved effect owner and operation name. Constructor payload projections
share the reconstructed payload types for their selection. These shared views
do not change the divisor judgement.

For a supported constructor projection, the selected declaration supplies the
payload template. A fixed `Int` payload still supplies `Int` in a `let` or
`match` pattern even if the constructor argument is ill-typed, unresolved, or
absent. The pattern tag and arity must match the selected declaration. A
payload that depends on an unresolved type parameter does not supply `Int`.
The proof can follow a whole, unshared constructor type parameter to a literal
or written parameter input, but does not infer a generic instance from a
recovery type.

A call through a resolved local binding can use the result type of its
written function type. The binding can be an alias or obtain the callable
from a written record type through a field read or record pattern. For
example, `let f = r.f` can supply the result type for `f(1)`; this proof
follows the local binding, not an arbitrary callee expression. A named
pipeline such as `1 |> plus(2)` can use the written result of the resolved
nongeneric declaration after proving the target and insertion of the piped
argument. A pipeline with an inferred result does not supply this witness.
Neither proof uses a reported result type or admission decision as type
evidence. The written result supplies the operand type without admitting the
initializer or invocation. For an `if` with a final `else` or a `match`, at
least one result arm must independently establish `Int` at the selected path.
A known non-`Int` type at the same path contradicts that evidence, in either
arm order. For example, a join of two failed nongeneric calls with written
results `{n: Int}` and `{n: Bool}` does not supply `Int` for `r.n` after
saving the join in `r`. A later join does not erase the conflict. The
certificate rejects a reported refusal in this case even if no operand
type was reported. In contrast, it requires the refusal at a constant
zero when the supported proof establishes `Int` for both operands.
A missing path is not a competing type. A failed block prefix, an unselected
field, or a nested zero-divisor refusal does not itself contradict the
selected type.

For an operator with independently established primitive input types, the
certificate applies the existing `operator` result rules. For example,
`x == 1` with `x: Int` supplies `Bool`, and `1.0 + 2.0` supplies `Float`.
Each can contradict an `Int` at the same selected path. Incompatible inputs
such as `true + 1` supply no competing result. If the certificate cannot
establish the inputs but the operation could have a result, the selected
path comparison is unsupported, not an agreement or a proved conflict. For
example, equality between two records does not certify a `Bool` result in
this scalar proof, even though the compiler supports structural equality.
A reported refusal cannot resolve the unsupported comparison.

The proof does not use operand type hints, recovered expression types,
retained match binding types, or the divisor observation to establish `Int`.
It distinguishes a contradiction from a missing type premise. For example,
an unresolved selection or an incompatible numeric operand can contradict an
observation, whereas a call whose generic result cannot be reconstructed
leaves this comparison unsupported. In particular, the written-result proof
for a fixed nongeneric call does not cover a failed ordinary generic call. The
divisor certificate cannot use the generic declaration's fixed written
result as evidence of `Int`. Such an unmodeled result could supply a competing
type. An independently established `Int` in another arm does not certify
agreement, including after a later join. The certificate can still reject
an observation if the modeled arms already prove a conflict. A field or
constructor payload selected from a failed generic call's fixed result is
also outside the proof. This includes a local invocation of a callable
field selected from that result by field access or a record pattern, whether
selected directly or after one or more joins.
Unsupported does not mean that no divisor diagnostic is required. The
[`fixed generic call check`](../../../examples/specification/check/integer-zero-divisor-fixed-generic-calls/)
checks the compiler's callable-field diagnostic, including after an `if`
whose arms both fail. It also contrasts valid payload projections with wrong
owners, impossible tags, wrong arities, duplicate bindings, and results that
depend on ordinary type arguments. The
`examples/specification/check/integer-zero-divisor-saved-generic-payloads/` case
checks the same diagnostic outside the proof after a binding read or nested
constructor selection. The
`examples/specification/check/integer-zero-divisor-projected-generic-payloads/`
check covers the diagnostic after a field read, a compiler `Ok` success projection,
or a join of two failed arms with the same written result. These are also
outside the divisor certificate. The
`examples/specification/check/integer-zero-divisor-compound-payloads/` check
compares direct destructuring with later field selection, local invocation,
and `?`. The check in
`examples/specification/check/integer-zero-divisor-callable-record-alias/`
checks the CLI diagnostic after saving and reading a selected callable.

Before proving an `Int` type through a constructor payload in a `let` or
`match`, the certificate follows the selected fields of the enclosing record.
It then checks the whole selected constructor pattern, including nested
payloads, against the independently reconstructed subject. An absent field
outside the selection does not refute it. When a record pattern repeats a
field, only the first occurrence can supply a direct field binding or a
constructor selection for the proof. A refusal through a binding from a
later occurrence contradicts that selection. The certificate uses written
types or the selected constructor's declaration, not admission of its
arguments. It also checks the
[names visible at the pattern](../name-resolution.md#value-calls-and-shadowing)
and that the selected binder can enter scope in pattern order.
It reconstructs lexical scopes from parameters, ordered body and block lines,
defer layouts, and arm patterns. A registration inherits names visible at
its position; declarations in its body stay in that body. A nested
registration still sees earlier declarations in its parent body during
recovery. That visibility does not admit the registration. A separate
registration does not see those declarations. A
sibling binder in the constructor that conflicts with a visible local or
parameter refutes the selection. For a `let`, a prior `defer` capture permits
replacement only of the binding identity selected by the deferred reference.
A `match` arm cannot use that exception. A bare spelling without a recorded selection
cannot establish a capture. When a required layout is absent or inconsistent
with the expression order or direct markers, the certificate does not infer
registration boundaries from marker order. If the facts do not establish a
required scope or capture, the comparison is unsupported unless other
premises already prove a contradiction. An unsupported comparison does not
certify a refusal, even when a refusal fact is present. The
[wire tests](typing-facts-tests.pl) exercise this distinction by adding and
removing observations. A known absent record field in a sibling payload
refutes the selection, even if the requested payload is a fixed `Int`.
In unscoped source facts, a qualified head can also refute the
selection if its declared type and tag establish a nominal owner different
from the subject's. This applies to both source ADT
subjects and modeled builtin subjects: `B::Some(n)` does not select a builtin
`Option<Int>` payload even if the source type `B` declares `Some(Int)`. A
source type named `Option` is also a distinct owner. A proven owner conflict
refutes the pattern even if the tag and payloads would fit the builtin, and
even when the conflict is nested in a sibling payload. This does not rule out
an unqualified `Some` selected against the builtin subject. A divisor refusal
observed through an incompatible pattern is inconsistent with the pattern.
In scoped project facts, a short declaration ID and a matching tag do not
establish the owner of a qualifier that could be an import alias. The model
can still use a bare tag against the reconstructed subject type. A qualified
head without independent owner evidence leaves payload selection unsupported
unless another premise proves the pattern incompatible. Neither a reported
refusal nor a retained pattern selection fills in the missing premise.

The [fact tests](typing-facts-tests.pl) distinguish an absent field in an
unselected part of the enclosing record from an absent field in a payload
of the selected constructor. They also cover duplicate field labels and
subjects whose shape cannot be reconstructed. They remove an observed refusal
on a valid selection and add one on an incompatible selection, including
a same-tag owner mismatch. The scoped project check distinguishes a bare
tag that certifies refusal from qualified heads that stay unsupported:
an alias spells the name of a standard type but resolves to a different
owner, and a valid qualified head selects the expected owner in the compiler.
Neither qualification certifies refusal without independent owner evidence.
At the lexical boundary, the tests distinguish a capture before an attempted
replacement from one after it. Removing the capture's binding selection
leaves the comparison unsupported with or without a refusal observation.
For nested written record fields, the tests also remove a refusal for an `Int` field and forge refusals for nonzero
divisors or `Bool` fields. The wide-pattern regression checks a
refusal at each constructor payload position for both written and generic
constructors. The checker shares payload types only for the same reconstructed
subject and constructor path. It checks the substitution for that selection
once and instantiates each template using only the binders it references.
Each selection requires the pattern arity to match. It reads payloads and
value arguments by ordinal without rescanning their sequences. The wide-record
regressions cover parameter, pipeline, and effect-operation results. They
compare proof work as record width and field reads grow together, excluding
fact export and other certificates. This is not a general pattern admission
check. The compiler's diagnostic-only selection does not by itself publish a
checked binding. A match hint can supply a ground recovery binding separately,
for example after saving or wrapping a refused generic call. That binding does
not admit the scrutinee. The semantic regression in
`crates/veln-sema/src/tests/integer_divisor_recovery/ordinary_generic_calls/constructor_paths.rs`
contrasts these cases with a direct match and checks that the refused call
supplies no generic instance, invocation effects, or private return constraint.
See [private inference](../types.md#inference-rules) for the distinction
between independent type evidence and rejected evaluation.

The divisor certificate does not reconstruct independent operand types
through the success projection of `?`. When the proof needs that projection,
it does not certify the presence or absence of a divisor refusal, or the
non-admission of a consuming call based on that refusal. The separate
[postfix projection comparison](#postfix-projection) checks types without
reconstructing the origin of the success type. It cannot distinguish a type
supplied by context to a bare `Err`, directly or through an unannotated
constructor pattern, from independent success evidence in a branch arm.
If the proof cannot resolve a pattern's payload path, it may leave the
projection unsupported rather than prove that a divisor diagnostic is absent.
The `examples/specification/check/integer-zero-divisor-constructor-provenance/`
check distinguishes contextual and independent payload types through `?`.
The [`pattern selection check`](../../../examples/specification/check/integer-zero-divisor-pattern-selection/)
compares the complete diagnostic sets for invalid patterns and valid patterns
with failed inputs. It also distinguishes calls through valid callable
payload bindings from calls through recovery bindings of malformed patterns.
These are direct CLI checks, not coverage of a new model rule or observation
field.

Both arms of an `if` can use a fixed nongeneric signature to supply `Int`
even when neither call is admitted and the join has no reported type. The
[fact tests](typing-facts-tests.pl) remove the refusal observation for that
input and check that the comparison detects its absence for `/` and `%`. The
comparison does not require the observation for a nonzero divisor, or when
the proof would need a failed call's fixed generic result. The fact tests
also check unchanged and altered observations from the CLI operand-path
example linked from
[Constant integer divisor admission](../types.md#constant-integer-divisor-admission).
Rule coverage does not verify recovery boundaries outside this proof; the
linked CLI examples check the diagnostic separately from the original errors.

Separately, the direct call certificate checks admission, not
whether the diagnostic is present. For a division passed as an argument to a
fixed call, the tests check that it rejects a forged admission both with and
without its matching divisor observation. The tested dividend forms include
calling a local bound to a callable field and invoking a fixed pipeline. Both
forms have nonzero and dynamic divisor controls that admit the enclosing call.
A written `Bool` result disproves a forged divisor observation even when the
reported result is changed to `Int` or omitted for a pipeline and the operand
refusal is removed. The [generated comparison](#generated-comparisons) varies
the selected arm type and ordering through block tails, aliases, and
decomposition.

For an annotated local function value, the direct call certificate also
follows the resolved binding to a fixed source call in its initializer. If
that call requires a statically refused divisor argument, the annotation can
supply the callable shape but not admission. A direct invocation of that
local contributes no invocation effects and cannot serve as an admitted
handler argument. This witness requires an ordinary call at the initializer
root. The [pipeline comparison](#pipeline-invocations) checks the effective
argument list but does not supply the initializer witness.

An independent refusal proof for a directly supplied argument requires both
`Int` operand types along these supported paths and a constant-zero proof.
It does not certify which
[omitted private returns](../types.md#inference-rules) or [ordinary generic
bounds](../types.md#inferred-generic-direct-calls) depend on a refused result.
The semantic regressions in
`crates/veln-sema/src/tests/integer_divisor_recovery/dependent_calls.rs`
check those separate boundaries: a dependent wrapper cannot publish a
recovery return, and an independent argument can supply context without
admitting a call that uses a refused comparison.

### Pipeline invocations

`pipeline_insert_first` prepends the left operand to the written arguments of
an already resolved named call. The [direct call certificate](#direct-calls)
then checks the effective argument list, result, admission and invocation row.
For a fixed signature, the [divisor proof](#constant-integer-divisors) applies
also to the inserted argument. For example, `(1 / (1 - 1)) |> take()` is
refused even if the division reports `Int` for recovery. The proof does not
need the divisor diagnostic to disprove an admitted invocation. An otherwise
valid `(1 / (2 - 1)) |> take()` is admitted and contributes the invocation row
of `take`. The [fact tests](typing-facts-tests.pl) check both outcomes.

The right-hand node counts only as a target role after this comparison; it is
not checked as a second call. A final refusal at the right-hand subject is
checked against its core form by `pipeline_refuse_expression` (not a call)
or `pipeline_refuse_indirect_call` (a call without a name-path callee). This
checks that the pipeline has no synthesized type or invocation row; it does
not turn the right-hand expression into a target role. An arity or argument
type error in a named call does not attest to refusal of its form. Missing
decisions, parse recovery placeholders, and unsupported invocation types do
not get a pipeline certificate.

## Direct calls

### Standard provider state allocations

For a selected `state` declaration owned by the standard `std::io_provider`
module, the invocation decision records the resolved declaration, arity,
admission, and the argument check. The certificate uses an independently
checked initializer and, when present, a concrete state expectation.
`provider_state_context` takes the stored type from that expectation;
`provider_state_inferred` takes it from the initializer and
`provider_state_variant` forgets a constructor tag while keeping the nominal
arguments. `provider_state_nominal` supplies the owner and type of the cell.
The `provider_state_types` and `provider_update_types` fixtures check
signature derivation only. Their row is the row of that signature, not the
invocation effect of a rejected call.
For example, `Bool` does not initialize `State<Int>`, even if the rejected
call retains that `State<Int>` result for recovery. An admitted allocation
contributes `concurrency`; the refused allocation contributes no invocation
row. Other packages do not receive this specialization. Missing ground
initializers and other arities still lack certificates here.

For a selected standard `update` call, `provider_update_callback_result`
uses the independently checked cell, context value and callback. It derives
`T` from `State<T>` and `R` from the callback's returned `result` field, not
from the observed type of the entire invocation. `provider_update_callback`
requires a pure `fn(T, C) -> {state: T, result: R}`; assignability checks the
replacement and effect row. For example, an `Int` cell refuses a callback
returning `{state: Bool, result: String}` or a callback requiring `stdio`.
A refused update contributes no invocation effects. This comparison does not
cover callbacks without an independently typed `result` field, incomplete
operands or other arities. Filesystem operation behavior still requires host
execution.

### Resolved targets

A checked direct or local call, contextual helper or contextual constructor identifies
its target without evaluating it as a value. The [target rules](typing-fixtures/expressions/accepted/targets.pl)
check that the target belongs to the same body, has the selected spelling
and carries neither a separate expected or synthesized type, a value
reference or instance, nor invocation effects. `target_application` checks
the explicit argument layer separately from the name. For a helper, both
`prelude` and `prelude_builtin` qualifiers require an actual helper identity.
An unrelated helper qualifier [fails](typing-fixtures/expressions/rejected/targets.pl).
`target_imported` checks that a qualified external target ends in the
selected declaration name without redoing module or package resolution.
`target_public_alias` checks the final segment of the selected published path,
not the name of its original declaration. For a fixed alias call, the observed
path must match the invocation's selected path and the alias key must match
its decision's terminal declaration. `synth_direct_effects` then compares the
arguments, result and row against that declaration. For instance, when a
public alias `forwarded` targets `terminal(Int) -> Int`, `forwarded(42)` is
admitted and `forwarded(false)` is refused; the callee spelling is neither a
separate value nor a signature source.
For a local alias, `target_local` checks the name of the selected unannotated
binding in the owning body. Its retained original declaration must agree
with the selected call origin. The application substitutes the original signature;
the alias adds no type or effect arguments of its own. This applies to an
ordinary-only scheme whether its arguments are written or inferred. With
omitted arguments, a reported instance is checked by the existing inferred
call comparison; it is not evidence that the callee selected that alias.
For a fixed-arity ordinary scheme alias with an omitted type list,
`fixed_call_missing_argument`, `fixed_call_extra_argument` and
`fixed_call_argument_prefix` can also refuse too few or too many value
arguments before there is an instance. The selected declaration and the
number of argument nodes suffice. The refused call must have no synthesized
result, invocation effects or committed instance. The local alias comparison
requires a retained line binding; it does not resolve nested names. Refusals
of omitted joint calls and other uncommitted instances are not covered by this
arity check.

In a successfully checked body, an unannotated single-name binding can
retain a scheme without selecting a monomorphic value. When the binding
fact identifies an original declaration with ordinary type binders and the
initializer ends in that declaration's own name, `target_direct` or
`target_imported` checks the initializer's lack of an independent type or
effect. The recorded binding selects the declaration; the initializer's
spelling only determines whether this comparison applies. With a selected
source alias, `target_local` checks an earlier line binding in the owning
body and `target_public_alias` checks the selected published name. The
source and destination must retain the same original declaration. A failed
body is eligible only with both an explicit source selection and a retained
destination binding; selection alone does not certify a rejected binding.
Nested bindings and admission of a later application are outside this
comparison.

The name alone never establishes resolution. Unresolved calls, calls through
arbitrary expressions and helpers outside the modeled signatures supply no such certificate.

Coverage includes these target nodes in the full expression denominator and
reports their checked count separately from value and invocation checks. In
particular, a missing type on an arbitrary name is not a target certificate.

### Invocation

For a selected `std::prelude` declaration of `vec_len`, `vec_is_empty` or
`list_is_empty`, the [query certificate](fixed-helpers.pl) uses the known
collection operand, not the declaration's surface `A` token. It checks that
neither the collection nor excess arguments receive a type context, that the
result is the documented scalar with an empty invocation row, and that the
retained decision admits exactly one argument or refuses excess arguments.
The [query rules](typing-fixtures/expressions/accepted/queries.pl) do not
complete an unknown element type. Missing or incompatible collection
operands remain outside this comparison.

The [direct-call checker](direct-calls.pl) uses the declaration ID in a
retained decision to find the signature in the observed source or among its
project declaration inputs. It never resolves a target by spelling.
It checks bare calls and qualified imports with a matching terminal symbol,
complete monomorphic parameters
and result, a closed row of [built-in labels](../effects.md#effect-labels)
and no recorded instance. The last parameter may be variadic. For the
[generic subset](#committed-generic-instances), use the instantiated
signature instead. A misplaced or repeated variadic marker is
[outside the comparison](typing-fixtures/expressions/unmodeled/variadic-calls.pl).
A missing decision does not justify success or rejection.

For a local invocation, `target_local` requires a single name matching the
selected binding. Use the `local_target` key to look up its signature in the
caller's binding map, never a same-named function. The decision must have no
selected declaration. For example, a parameter of type
`fn(Int, ...String) -> Int effects [fs]` accepts `(1)` and `(1, "ok")`, but
not `()` or `(1, 2)`. Only the accepted invocations contribute `fs`. A missing
binding, pending initializer, specialized local instance or unclosed row does
not establish this signature. See the [target fixtures](typing-fixtures/expressions/rejected/targets.pl).

The arity flag must agree with the argument count, excluding the callee.
A fixed-arity call requires exactly one argument per parameter. With a
final `rest(T)`, the fixed prefix is still required but the tail may be
empty. Each supplied fixed argument gets its parameter type. Every trailing
argument gets `T`, not the `List<T>` bound in the body. Evidence IDs must
match the corresponding child IDs in order. Only an excess argument of a
fixed-arity call lacks both a parameter expectation and evidence slot.
A retained result must match the signature, even for a rejected call.

A composite argument identical to the parameter uses `assign_refl`,
including resolved owners and nested arguments. Unequal records use
[recursive width](#record-initializers). The checker compares an ADT base, singleton or proper finite set
with another such type when their type arguments are identical. For a
`resolved(Id)` observation, `Id` identifies the declaration, not the displayed
alias. A different owner cannot satisfy the parameter by spelling alone.
`assign_state_widen` and `assign_set_widen` widen to the same base;
`assign_variant_member` and `assign_variant_subset` require membership of
every supplied variant. Neither a base nor a larger set can narrow. These
rules assume resolved, normalized variant sets, not a list of raw source
alternatives.

For unequal arguments of the same immutable builtin, `assign_option`,
`assign_list` and `assign_vec` compare the element types recursively.
`assign_result` and `assign_dict` require **both** positions to widen in
the same direction. A singleton may widen to its base (`assign_builtin_base`)
or keep its tag (`assign_builtin_tag`), but it still has to satisfy the
complete argument comparison. For example, an `Ok` value cannot hide an
incompatible error type. Unequal arguments of a source ADT, even one named
`Vec`, still need variance metadata and are
[unmodeled](typing-fixtures/expressions/unmodeled/calls.pl). Rigid signatures still need instantiation.

For a [written callback result](typing-fixtures/expressions/accepted/callable-results.pl),
`synth_direct_effects` preserves the whole result, including its own effect
row. Calling a factory with `fs` that returns a callback with `stdio` charges
only `fs` at this node. Swapping the two rows or dropping the callback row
[violates the rule](typing-fixtures/expressions/rejected/callable-results.pl).
If a private declaration omits the result annotation and the inferred result
contains a function, the checker skips the call: recovery can retain a
provisional callback row that differs from the final signature.

For [closed callback parameters](typing-fixtures/expressions/accepted/callbacks.pl),
`assign_function` checks each fixed input and the variadic element in reverse
assignment direction, and the result in forward direction. Fixed counts and
variadic presence must match. `effects_empty` and `effects_next` require every
actual label to occur in the expected row. This comparison is local to each
function node: an input callback reverses the direction again, and passing a
callback does not invoke it. A pure callback can fill a parameter permitting
`stdio`; a callback requiring `fs` alone cannot. The comparison does not
resolve [open rows or nominal labels](typing-fixtures/expressions/unmodeled/callbacks.pl).

For [comparable arguments](typing-fixtures/expressions/accepted/calls.pl),
`synth_direct` and `synth_direct_effects` derive the signature result when
`fixed_next` consumes one accepted, assignable argument per fixed parameter
and `fixed_empty` ends both lists together. With a [variadic tail](typing-fixtures/expressions/accepted/variadic-calls.pl),
`rest_next` consumes one accepted argument assignable to `T` and keeps the
same element type for the next argument. `rest_empty` ends the tail.
A missing fixed argument, excess fixed-arity argument, invalid provenance
or [incompatible element](typing-fixtures/expressions/rejected/variadic-calls.pl)
prevents admission. The checker compares this local decision in both
directions. If an effective argument of a fixed call is a `/` or `%`
expression, the certificate uses
[independent `Int` evidence for both operands](#constant-integer-divisors)
and a constant-zero proof to derive `divisor_refusal`. For a
[pipeline](#pipeline-invocations), this includes the inserted first argument.
Completed operand observations alone are not enough. The proof requires
rejection at that argument slot and at the invocation, regardless of any
recovered result type. The certificate compares that proof with the reported
argument evidence and admission; it does not use them or the diagnostic
observation to establish refusal. The argument proof does not trace a read
of an earlier refused initializer. The arity check does not derive whether
the refusal was in a required or a surplus argument of an inferred generic
call, or what that means for an enclosing private result. The
[`private publication check`](../../../examples/specification/check/integer-zero-divisor-private-recovery-publication/)
checks the distinction at the CLI boundary.

The fixed-call certificate also does not prove that a non-tail read or one
refused branch rejects a whole argument with an independently supported
selected type. Regressions in
`crates/veln-sema/src/tests/integer_divisor_recovery/fixed_calls.rs`
check the slot, invocation, instance, and effects separately. These rules do
not derive private signature evidence through collections, match tests, or
schema helpers that require a refused input. Regressions in
`crates/veln-sema/src/tests/integer_divisor_recovery/required_inputs.rs`
check that boundary, including when a schema operand has an independent tail
or branch but prevents publication of the private result.
The summary counts admitted and refused calls separately from leaf checks.
Unavailable results and out-of-domain arguments do not count as checked calls.

The [standard numeric conversions](../standard-library-numeric-constants.md)
use these ordinary fixed-call rules. With the declarations already resolved,
`float::from_int` requires an `Int` argument and `int::from_float` requires a
`Float` argument. The second call's result is `Option<Int>`, not assignable to
`Int`. The [accepted](typing-fixtures/expressions/accepted/numeric-conversions.pl)
and [rejected](typing-fixtures/expressions/rejected/numeric-conversions.pl)
fixtures exercise ordinary call, reference, and result checking; they do not
resolve the imports or evaluate the conversions.

`synth_direct` uses an empty row. With `direct(Id,Params,Result,Row)`,
[`synth_direct_effects`](typing-fixtures/expressions/accepted/invocation-effects.pl)
uses the selected signature's row. The checker derives admission without
using the observed effects. An admitted invocation must contribute exactly
the signature's labels, even if the caller discards the result. A refused
invocation must contribute none. Label order and repetitions do not matter.
The checker compares argument nodes separately: refusing an outer call does
not erase an accepted inner call's effects or transfer them to the outer node.
A fixed named source call can use a closed nominal row if no enclosing
invocation or handler could have changed the observed effects. In a
successfully checked body, this also includes calls within the committed
arguments of selected ordinary invocations outside a handler. The outer
invocation must have ordered evidence accepting every argument. Scope passes
through ordinary blocks, conditional branches and match bodies of those
arguments, but not through pipelines, deferred statements or refused calls.
The expected row still comes from the inner declaration, not from either
call's observed effects. Prefer the selected declaration's resolved
`declared_nominal_row` and verify that its
labels match the signature before comparing the invocation. If there is no
such fact, each nominal label still needs an exact resolved operation or
handler selection in the source. Such labels use `ref(nominal,Identity)`,
distinct from builtins. The comparison never promotes an arbitrary unresolved
row label by its spelling. A row
with an [unresolved label or open tail](typing-fixtures/expressions/unmodeled/invocation-effects.pl)
still leaves the invocation unmodeled; it does not exclude its children.

## Private scalar evidence

The [program comparison](private-flow.pl) runs with the local certificates.
It checks a different denominator: the parameters and results identified by
`omitted`. A slot is supported when the model derives exactly one scalar type,
a [finite callable result](#private-callable-results) or a [collection result](#private-collection-results) for it. The final signature must contain that type, not `none` or a different
type. Without a witness or a proof of exclusion the slot is unsupported; distinct scalar witnesses mean conflicting.
Neither counts as a successful comparison.

`evidence(Path,Type,Status)` describes a scalar at a selected path, with the
outermost record field first. A literal or a written scalar signature supplies
an accepted witness. An omitted signature never supplies its own witness.
`flow_member` prefixes a label and `flow_select` removes only a matching one.
Unannotated aliases, destructuring and match bindings preserve the selected
path and status. For example, the `good` field in a record containing a
refused `bad` field can still provide `String`. A refused scalar invocation
supplies rejected evidence, never a constraint. See the [positive](typing-fixtures/expressions/accepted/evidence.pl)
and [negative](typing-fixtures/expressions/rejected/evidence.pl) fixtures.

Block tails, explicit alternatives of an `if` with `else`, and match results
contribute independently. For admitted, fixed, nongeneric direct calls,
arguments flow to omitted parameters and the callee result flows back to the
call. The last expression root can contribute an omitted return. Only accepted
whole-value evidence passes `flow_constraint` at either signature boundary.
The least fixed point is computed per source by tabling these flows. A cycle
without a seed establishes no type. The [source tests](typing-facts-tests.pl)
permute declarations and callers and corrupt the reported slots.

This checks positive scalar constraints, not completeness of inference or the
absence of every invalid constraint. It takes local call admission as input,
not as proof of generic instantiation. Generic calls without a committed
instance do not seed accepted evidence, even if a recovery type is present.
The comparison does not check [provisional recursive results](../types.md#inference-rules).
It does not check the types proposed while recursive calls are pending or
whether rechecking a required evaluation withdraws a proposed type. It does
not verify that an omitted parameter inferred from a provisional return is
published only when that return settles, or that independent caller evidence
remains available when the return is withdrawn. It also does not check
which competing constraint settles a tentative parameter or bound the work
of rechecking. The compiler regressions in the [Types references](../types.md#references)
check candidate withdrawal when a divisor occurs inside a record or match.
They also check work bounds when wildcard initializers, record bindings, or
matches sit alongside or carry a tentative dependency. Other cases outside
this comparison include a pending local read after `defer`, a type argument
solved by a sibling argument, and a constructor completed by context. If the
selected tail depends on the omitted return across a body with `defer`, scalar
flow reports an unsupported slot. It follows the dependency through resolved
calls, including mutually recursive declarations, without requiring call
admission.
Deferred statements inside scoped blocks also trigger this limit, including
when a constructor pattern selects a result from such a block. A discarded
recursive read or an unselected field does not by itself make the selected
result provisional. Independent scalar tails can still be compared.
The generic call regressions in
`crates/veln-sema/src/tests/generic_explicit_direct_calls/recovery.rs`
separately compare instance admission and invocation effects for compatible
and incompatible arguments.
The comparison does not classify unresolved type names from spelling alone.
Selection paths are bounded to eight steps; other composite signatures, heterogeneous
joins and contextual back-propagation beyond [closed wrappers](#closed-private-wrappers)
are outside this comparison. Deferred roots are not ordinary tails.

### Private collection results

For a successful body with an omitted result, the comparison can reconstruct
an entire nonempty vector or dictionary tail. It ignores the inferred
expectations written back onto the tail and members, as well as the tail's
observed type. Each member must be a literal, a written fixed parameter,
a nullary constructor of a local nongeneric ADT or an admitted nullary
nongeneric call with a written result. An omitted callee result cannot
justify itself through a cycle. Missing observations and members that need an
unavailable context provide no witness.

The comparison also rebuilds up to four nonempty literal levels with at most
16 members per literal. It joins bare instances of the same compiler-owned
immutable type from corresponding argument columns, up to the remaining
nesting bound. Direct empty vector members can use the independently joined
vector type of their own column in either order. A direct `{}` needs an earlier
independently typed dictionary contribution in that column; it remains record
syntax without that context. Empty members do not contribute types. A column
containing only empty members, or one with incompatible complete members,
does not establish an omitted result. A failed body supplies no positive proof
from this fragment. In particular, the certificate does not check whether
a refused prefix in a member block prevents publication of the collection
type despite an independent tail. The [`private publication check`](../../../examples/specification/check/integer-zero-divisor-private-recovery-publication/)
compares a member block with a refused prefix against an independently typed
block returned directly.

`synth_vector` and `synth_dictionary` fold ordinary contributions. For a
local source variant column, `source_union` instead checks against the
resolved declaration. For example, `[Ready, Closed, Ready]` retains two
variants of a three-variant type, not the base. Dictionary keys and values
contribute separately. The [certificate tests](typing-facts-tests.pl)
change the tail and published signature to the same incorrect type, including
a matching incorrect observation on an empty member. This still fails the
independent comparison.

### Private conditional results

For an omitted result whose tail is `if` with two single-expression branches,
Boolean conditions and branch values can be supplied by literals or by reads
of written parameters. `synth_conditional` handles the ordinary result and
`source_conditions` joins same-base source refinements with `source_union`.
The comparison does not use expectations written back onto either branch or
the observed conditional to obtain a branch type. A diagnostically failed
body supplies no positive result proof from this fragment.

A branch can also start with one unannotated simple binding whose initializer
has an independent type. The binding is available only in that branch. A
selected nullary source constructor supplies its singleton from the declaration;
a one-element vector and a selected `Some` then synthesize from their input.
For example, branches that bind `value` to `Ready` and `Closed` and return
`[Some(value)]` join the source refinements inside `Some` and retain both the
`Vec` and the `Some` wrapper. The comparison reconstructs those shapes without
using the recorded local, branch or slot type. Annotated locals, longer branch
bodies, other aggregate shapes and match patterns need separate witnesses.

### Private match results

A value test requires evaluation of the tested part of the scrutinee before
any arm can supply result evidence. This prerequisite stays with the match
result through block tails and resolved local bindings. The comparison
checks the scrutinee independently of the observed result and of any
recorded divisor diagnostic. In particular, a discarded division or
remainder with a provably zero `Int` divisor prevents testing a scrutinee
block's tail. A selected record field does not need an unrelated sibling,
but it still needs evaluation of the block prefix. A tested local can also
inherit a refusal from a branch of its initializer, including from an inner
match's scrutinee even when that match has a wildcard arm.

The comparison stops at the first top-level wildcard or binding arm. A
wildcard or binding within a pattern does not test its selected value. If a
required evaluation has no independent proof, the match path supplies no
witness and does not prove exclusion. A proved refusal excludes an omitted
slot only if all its selected paths are refused; an independent accepted
path can still support the slot. The [fact tests](typing-facts-tests.pl)
compare the direct and transported outcomes and reject a forged inferred
result. The prerequisite checker follows only supported lexical binding
facts and checks at most eight field, constructor tag, or payload selection
steps per path. Longer paths, arbitrary calls, and other unmodeled evaluation
shapes can leave a path unsupported. The field-selection example under
[Inference rules](../types.md#inference-rules) tests the compiler's handling
of saved records and destructuring separately from the certificate.

### Private vector contributed bounds

For a checked private function with an omitted result and a vector tail of
two to eight independently typed record or function parameter reads, a
contributed type that accepts every element is least: any other upper bound
must accept that contribution too. `contribution_first` and
`contribution_later` witness membership; `contributed_upper` checks both
membership and compatibility. Use the result only when there is one distinct
candidate after normalizing declaration identities. For callbacks, inputs
compare in the reverse direction; the proof does not manufacture a new
function type or a type for incomparable contributions.

Use the written parameters, not an expectation or a retained type on the
vector or its elements. Compare both the final signature and the tail type.
This fragment does not check open rows, generic source arguments requiring
exact-argument admission, failed bodies, or new structural joins when no
contribution is itself the bound. The [accepted](typing-fixtures/expressions/accepted/contributed-bounds.pl)
and [rejected](typing-fixtures/expressions/rejected/contributed-bounds.pl)
fixtures distinguish a compatible contributed type from a noncontributed
candidate or one that does not accept all elements.

### Private constructor results

For a successfully checked body with an omitted result, a selected constructor
at the tail can supply an independent singleton type. Payloads must come from
literals, written parameters, selected nongeneric nullary constructors or
another supported constructor application. The comparison follows at most
three nonnullary constructors on any path and eight payloads per application.
It does not read the inferred expectation or type written onto the tail or
children. Failed bodies, calls returning an ADT rather than constructing one,
and payloads that require contextual completion are not witnesses.
A [nonempty collection payload](#private-collection-results) can also supply
its independently rebuilt type. This additional comparison does not apply
when the helper is referenced as a function value: a concrete callback
result can fix the helper's published result before comparison with the tail.

`check_source_constructor` checks a nongeneric declaration's fixed payloads.
`inferred_option_some` and `inferred_source_direct_payloads` handle a single
whole-payload position per type parameter. `repeated_source_payloads` joins
all payload positions when the same single parameter is the complete template
in each position. `payload_source_column` and `payload_ordinary_column` check
that the contribution count matches the declaration; `joined_column` checks
the source variant or ordinary join. As a generic contribution, a singleton
that exhausts a one-variant source declaration joins to the base by
`union_complete`, without changing the type of the constructor expression
itself. `nested_source_vector_payloads` checks the declaration with one binder and
exactly two payloads, one `T` and one `Vec<T>` in either order. It joins the
direct contribution with the vector's element type. An empty vector is not an
independent witness for the element type even when the direct argument can
complete it during compilation. Incompatible contributions, other mixed
templates and deeper substitutions are not inferred by this fragment.

### Private callback inputs

For a direct monomorphic function reference, `callback_direct` can supply
an omitted scalar parameter from its position in a complete fixed function
expectation. `callback_local` permits the same evidence from a read of an
unannotated single-name binding initialized by the reference or by another such
read. For example, `let f = cb` followed by `let g = f` and returning `g` as
`fn(Int) -> Int` constrains the parameter of `cb`. These bindings carry the
terminal declaration identity, so there is no separate depth limit. An annotated
binding supplies its own context at the initializer but does not carry this
identity to later uses. A shadowing binding replaces the visible name for later
reads without changing aliases already formed. The checker uses declaration
and binding identities, not the observed reference type or published omitted
parameters.

The [private comparison](private-flow.pl) excludes self-references, failed
caller bodies, variadic signatures and incomplete or rigid expectations.
[Recovery](typing-fixtures/expressions/rejected/evidence.pl) cannot seed a
parameter. Distinct witnesses conflict. The expected return is not itself
a seed: an identity callback can derive its result through the parameter
and body tail, not directly from the callback expectation.

### Private callable results

A factory returning the name of a monomorphic declaration can supply a
callable result independently of its callers. `factory_reference` uses
`synth_reference` with the declaration's fixed and variadic parameters,
result and [latent effects](typing-fixtures/expressions/accepted/factories.pl).
For example, if `one` returns `output` and `two` returns `one`, an effect
on `output` belongs to the innermost callback, not the invocation of `one`.
The observed effects of each declaration are premises, not inferred here.

The [tabled comparison](private-flow.pl) follows resolved tail references
until it finds a written result. No omitted result or observed reference
type supplies its own witness. A cycle without a written end remains
unsupported, as do generic selections, omitted callback parameters and
unresolved rows. A [lost effect or changed variadic shape](typing-fixtures/expressions/rejected/factories.pl)
is a mismatch even when the caller expects a different result.

## Generated comparisons

Build `veln-repo-typing-oracle` in the default debug profile. From the
repository root, run the pull request sample with:

```sh
bash scripts/agent-run swipl -q --on-error=halt -f none -l docs/specification/typing/generated-programs.pl -g 'generate(2,73)' -t halt
```

The [generator](generated-programs.pl) runs literal synthesis backwards for
`Int`, `Bool` and `String`. At each depth from zero to the bound, it chooses
a seeded literal for each sequence of record projections and inferred or
explicit identity applications. The compiler must accept the program and
infer the model type at the unannotated initializer. Replacing only the
literal must invalidate an argument or the later annotated use, and the
compiler must reject the program. A parse error or a difference from the
canonical formatter is not a typing rejection: both fail the comparison, as
does rejection by the executable source grammar. For standalone generated
sources the generator reuses one observer process per seed. Each request
still parses, checks and reports facts for a fresh module; the reply includes
its own rejection status and a versioned fact batch. Project examples keep
separate invocations with their own roots.

The [ordered handler comparison](#ordered-handler-applications) checks the
inferred row for admitted and refused constructions in both entry orders.

For each sequence of aliases, field selections and destructuring, and separately
for each sequence of `begin`, `if` and integer `match` up to depth two, a rejected
`renamed<Int, Missing>(42)` must not constrain `relay`. An independent string
caller must determine both omitted slots. Reversing the two calls, the two
helper declarations or both must preserve the signature and corresponding
call decisions. The comparison pairs calls using the known permutation rather
than comparing source-local IDs. It checks selected observations, not IR
or diagnostic equality. Up to depth two the generator also combines a saved
`Ok` and `?` with each of those carriers or another saved success. These
programs return `Result<(), String>` so that propagation itself is valid.
At the same bound, each [constructor pattern](#constructor-pattern-evidence)
can precede or follow every other carrier in this sample, including another
pattern. The two list choices select the head or the head of the tail and
keep a clean integer in the other position. The wildcard arm returns the
same refused input. Without the independent caller both slots must remain
unresolved; the clean position must not leak into the selected path.

At each positive depth the generator also builds a [closed chain](#closed-private-wrappers)
of that many private functions. Without a second caller all wrapper results
and both identity slots must be excluded. Adding a string caller must make
every slot supported. Reversing declarations or calls must preserve the
corresponding argument and producer decisions. Reduction shortens the chain
and reconnects the remaining functions before checking the same failure.

The scheduled check uses depth four and seeds 73, 127 and 509. On a mismatch,
the generator reports the seed and a shortest subsequence of wrappers retaining
the failure category. The bound limits both generation and reduction; this is
not minimization over arbitrary programs.

## Uncommitted scalar producers

For ordinary explicit generic calls with a scalar result, matching arity and
local admission but no committed instance, `uncommitted_result` classifies the
result as rejected evidence. This checks the consequences of a missing
commitment, not whether resolution should have succeeded. A direct use at an
omitted unary parameter must report rejected evidence and no admission. The
comparison also follows up to 32 edges through aliases, block tails, selected
record fields, destructuring and match bindings. At `if` with `else` and
`match` results, `reject_alternatives` requires the same rejection for that
selection in every arm. The tabled traversal shares repeated subpaths. One
unsupported arm prevents this proof; an independent accepted scalar can
still constrain the signature. Neither a condition nor the scrutinee is a
result alternative.

For a private identity whose parameter and result were both omitted, the
checker can also prove a negative result. Every occurrence of its name must
be a direct, discarded, non-tail expression call with no expected type.
`rejected_only` and `rejected_more` require at least one such call and no
accepted or recovery argument. Both signature slots must remain unresolved;
they are counted as `excluded`, not `unsupported`. This differs from an
unseeded recursive cycle, which the model leaves unsupported. See the
[evidence fixtures](typing-fixtures/expressions/rejected/evidence.pl) and
[generated comparisons](#generated-comparisons), which also remove the clean
caller and check both omissions for each generated carrier sequence.

### Independent private arguments

For the same closed set of discarded identity calls, trace each argument
back to a scalar literal or an uncommitted producer without crossing a
signature boundary. `clean_alternatives` requires all alternatives at a
selection to contribute the same accepted scalar. When every use is known
and the accepted inputs agree, each such call must report both accepted
argument evidence and admission. For example, `relay(r.good)` with a
literal `good` field must still be admitted when `r.bad` is rejected.
A false rejection must not silently remove the only independent witness
from the graph. Mixed, incomplete or conflicting selections cannot justify
this comparison. See the [corrupted observations](typing-facts-tests.pl).

### Committed explicit scalar producers

`private_explicit_scalar` substitutes complete written scalar arguments in
written parameter and result types, then checks independently readable
literals and written scalar parameters. The selected ordinary generic
function must be pure and fixed-arity. The observed result, instance and
admission must agree before the check adds a scalar witness; a mismatching
argument adds none. Neither the caller expectation nor the inferred private
slot is used as a premise. Other type arguments and argument producers remain
outside this comparison.

### Closed private wrappers

A discarded identity call can instead receive the result of a parameterless
private function. The comparison follows up to 32 such functions. Each must
be nongeneric, have an omitted result, have exactly one resolved use and
contain only a call returning the next result or the uncommitted scalar.
All other uses of the identity must be discarded calls with literal arguments.

With no other callers, `wrapper_unresolved` requires the identity slots and
every wrapper result to stay unresolved. With agreeing independent callers,
`wrapper_context` checks that their scalar type reaches every wrapper result.
For example, `relay("ok")` can supply `String` through `relay(pass())` to
`wrap()` when `pass` returns `wrap()` and `wrap` returns the rejected
`renamed<Int, Missing>(42)`. The rejected `Int` is not a constraint, even
when the outer call is admitted. The [certificate tests](typing-facts-tests.pl)
check both orders and corrupt each intermediate result. Shared uses, cycles
and conflicting callers do not establish either wrapper proof.

A written scalar return also supplies an independent caller when the last
ordinary expression is the direct call to such a chain. `flow_caller`
transports only [accepted evidence](typing-fixtures/expressions/accepted/evidence.pl)
from that result through the omitted results. For example, a `String`
caller returning `pass()` directly supplies `String` to both `pass` and
`wrap`, not the rejected `Int`. Neither the observed call expectation nor
the inferred wrapper results seed this proof. Discarded calls and deferred
roots do not inherit the return. The comparison requires the terminal
uncommitted producer: a function returning a known callback can have an
independent result that conflicts with the caller.

### Callback-dependent publication

For a uniquely called nullary wrapper, compare a tail call to a joint
identity with a written primitive argument and a two-expression block.
The block binds a nullary function reference with a written primitive
result, then invokes that same binding. Compare the selected signature's
single nominal effect with the complete resolved written annotation at the
binding initializer. An omitted annotation keeps the declaration row.
Compare the full effect identities, not the written path or the initializer's
reported expectation. For example, the [project fixture](typing-fixtures/projects/private-publication/main.veln)
accepts `imported::Ask` for `imported::request` and rejects the distinct `Ask`
declared in the caller. The nominal private-result corpus case uses its
same-root `check .` project and preserves the existing scalar witnesses;
the imported callback supplies an additional `Int` result. Open and
multi-effect annotations remain outside this comparison.

`publish_matching` and `publish_annotated` require accepted argument
evidence, a committed identity instance and the primitive wrapper result.
A different label prevents commitment and the identity invocation contributes
no effects. `publish_incomplete` then leaves the result unresolved unless
`publish_independent` has an independent written caller annotation. In
`examples/specification/check/generic-joint-public-private-effect-publication-json/case.toml`,
that annotation supplies `String`, not the attempted `Int`. The inner
callback invocation still reports `Other`; the outer call cannot add
`stdio`. The comparison checks the two invocation rows separately, not
the full enclosing effect summary.

## Selected joint wrappers

A unary private function whose body and written result are both unit cannot
constrain its omitted parameter on its own. The [comparison](private-flow.pl)
checks all uses together, including a unit-valued tail call. Each argument
must be a scalar literal or a uniquely used nullary private wrapper whose
tail selects a literal, a joint scheme without a value instance, or an
explicit joint call without a committed instance. The declaration identity,
not the spelling of an alias, determines whether the scheme binds both
ordinary types and a row. The selected path must agree across alternatives.

In `examples/specification/check/generic-joint-public-selected-transport-json/case.toml`,
the independent string and the clean field supply the same context for the
blocked wrappers. `joint_witness` checks that this context reaches the
parameter and every blocked result. With neither independent source,
`joint_unresolved` requires all of them to stay unresolved. Unknown uses and
[conflicting inputs](typing-fixtures/expressions/rejected/evidence.pl) prove
neither conclusion. The observed wrapper result is never a seed.

### Selected aggregate callers

For the same unit sink, `aggregate_unresolved` checks a wrapper with one
blocked joint member and no other caller. A single-element vector or
single-entry dictionary cannot determine either omitted slot by itself.
With one independent literal aggregate, `aggregate_independent` instead
checks the parameter and wrapper result against the complete type supplied
by that caller, in either order. `member_clean` requires the same accepted
sibling in the same position. For example, `{1: blocked}` together with
`{1: "ok"}` supplies `Dict<Int, String>`, not the
[reversed type](typing-fixtures/expressions/rejected/aggregate.pl).

For a constructor, the observed singleton must identify `Some` or a local
binary variant whose payloads are its two parameters in declaration order.
The [result](typing-fixtures/expressions/accepted/aggregate.pl) retains the
tag. Neither the observed type arguments nor the inferred wrapper context
supply the missing member. Without a resolved singleton, with conflicting
siblings or with additional callers, this comparison supplies no proof.

## Result evidence

`flow_ok` and `flow_err` prefix the selected path with `payload(ok)` and
`payload(err)` respectively, distinct from the atom for a record field.
`flow_try` consumes only the outer success step. It preserves nested paths,
types and status: a rejected success payload remains ineligible for
`flow_constraint`, even with an independently known enclosing `Result` type.
An error payload supplies no success evidence. These are transport rules,
not a replacement for the [error compatibility check](#postfix-projection).

The [private comparison](private-flow.pl) follows a unary builtin constructor
with a contextual `Result` and matching singleton, including an annotated
local. It uses payload evidence, not the annotation, as input. For a clean
`Ok(42)` the selected value can determine `Int`. With an uncommitted producer
in that position, the [rejected-only check](#uncommitted-scalar-producers)
requires both slots to remain unresolved. The same transport rules run
backwards from the argument to select the producer. An `Err` alone supplies
neither proof; the slots remain unsupported in this comparison.

## Constructor pattern evidence

For a saved, nongeneric local source constructor, use the selected pattern
position to check the invocation row of a nullary callback. Follow at most
32 steps through local bindings, record fields, block tails and a matching
constructor pattern. The constructor singleton and payload declaration
identify the variant and its concrete callable type. The original reference,
not the annotation, distinguishes a matching monomorphic declaration from
an uncommitted joint generic. `saved_clean` retains the former's row;
`saved_refused` gives the latter an empty **invocation** row. Neither rule
adds initializer evaluation to the call. In
`examples/specification/check/generic-joint-public-concrete-payload-locals-json/case.toml`,
`fs` belongs to the initializer, `db` belongs to the clean call and the
rejected call does not contribute `net`. This additional check does not
count as a complete expression certificate or prove a private result.
An unavailable path proves neither an invocation row nor its absence.

For a resolved builtin payload, `flow_pack` prefixes the path with
`payload(some)` for `Some`, or `payload(head)` or `payload(tail)` for
`Cons`. The [Result rules](#result-evidence) supply `payload(ok)` and
`payload(err)`. A matching pattern uses `flow_unpack` to consume just
that step. The remaining path, type and status are unchanged: selecting
`Cons(_, Cons(x, _))` follows `tail` then `head`, not the outer `head`.
An identically named record field cannot supply either step. The
[evidence fixtures](typing-fixtures/expressions/accepted/evidence.pl)
check transport independently of constructor resolution and call admission.

The [private comparison](private-flow.pl) connects a contextual builtin
constructor to its matching singleton, then follows the selected positions
through annotated locals and match bindings. An annotation supplies the
carrier shape, not an independent caller. If every arm selects an
[uncommitted scalar producer](#uncommitted-scalar-producers), the receiving
identity must refuse that argument. With no other use, both omitted slots
remain unresolved; an independent literal caller determines both slots in
either order. A missing path is not a rejected witness. This check does not
resolve source-defined constructors or determine pattern exhaustiveness.
