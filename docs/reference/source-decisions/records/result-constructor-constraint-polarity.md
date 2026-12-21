---
role: reference
authority: supporting
update-when: Function type variance, constructor, ordinary generic-call, or generic function-value constraint polarity, bounded join or meet selection, explicit-context ambiguity, or pending-local retained-bound completion behavior changes.
---

# Constructor Constraint Polarity

## Decision

Use contravariant function inputs and covariant function results when nested
constructor payloads contribute generic inference constraints. Record fields
preserve the incoming polarity. A resolved named-constructor argument composes
that polarity with the checked classification of its parameter. The current
[type specification](../../../specification/types.md#bounded-joins-and-meets)
then selects only a bounded join or meet that Veln can represent.

This choice gives function replacement its ordinary directional meaning: a
replacement result can be more specific, while a replacement input must still
accept every value accepted by the expected function. It also lets ordinary
constructor checking and inferred private signatures use one polarity model
without adding declaration-site variance syntax.

[Ordinary generic direct calls](../../../specification/types.md#inferred-generic-direct-calls)
also use this polarity model and the same representable bounded joins and
meets. They collect bounds from admitted arguments and the available result
context for an independent instance instead of specializing the rigid
declaration. If an argument's required evaluation is refused, its provisional
bounds are discarded before selection. This admission filter does not reverse
or otherwise change the polarity of bounds that remain. The type specification
owns contextual projection, equality bounds, and the boundary between immediate
ambiguity and pending-local completion. A pending initializer retains its
admitted argument bounds; a later concrete context must satisfy them before
completing that one monomorphic instance. A rejected completion context leaves
those retained bounds unchanged so a later valid context can complete it. This
reuses the same bounded selection rather than adding defaults or a second
polarity model. Joint type/effect inference remains outside this boundary.

[Generic monotype function-value selection](../../../specification/types.md#generic-declarations-as-monomorphic-function-values)
uses the same model for a complete expected callable type. Contravariant inputs
and covariant results jointly constrain one independent ordinary instance,
including nested records, ADTs, and function types. Selection must satisfy the
whole expected type, including concrete effects, and determine every binder.
This avoids a separate callback inference rule or an arbitrary default for an
unused binder. A failed selection leaves the reusable declaration and local
inference facts unchanged. The
[`semantic tests`](../../../../crates/veln-sema/src/tests/generic_monotype_function_values.rs)
corroborate nested structures, enclosing rigid types, and rejection-state
preservation. Incomplete expected types do not gain pending completion, and
aliases of the selected value retain only its monotype.

[Transparent local scheme aliases](../../../specification/types.md#local-generic-function-scheme-aliases)
of ordinary-only declarations reuse the owning declaration's constraints for
each call or complete monotype selection. Keeping the scheme does not specialize
it at the first use or add a new polarity model. A pending call result still
completes one monomorphic instance under the retained-bound rules above; it is
not the retained function scheme. Within a generic call, independent sibling bounds or the available
result context can complete a list or record member's expected callable type
before monotype selection. This remains a per-use selection under the same
bounded constraints, not a new quantifier or a pending polymorphic aggregate.
Rejecting that selection leaves the reusable scheme and other local facts
unchanged. The
[`local-alias semantic tests`](../../../../crates/veln-sema/src/tests/generic_local_scheme_aliases.rs)
corroborate bounded record selection, independent instances, and rejection-state
preservation through this boundary.

Joint local and public aliases retain both ordinary and effect-row binders, but
do not extend this ordinary inference or monotype-selection boundary. Their calls
fix every ordinary type explicitly and infer only the effect row under the
[explicit joint-call rules](../../../specification/types.md#explicit-types-with-an-inferred-effect-row).
Scheme retention therefore does not imply omitted-argument joint inference or
pending joint-result completion.

An unselected callback's declaration-owned rigid binders are not independent
bounds on the enclosing call. Treating them as such would confuse a reusable
scheme with an already selected monotype and could let an unresolved callback
appear to determine the call's instance. Fixed binder-free callable structure
can still contribute, as can independent record fields. The current
[monotype selection rules](../../../specification/types.md#generic-declarations-as-monomorphic-function-values)
require complete context before selection and exclude later-statement
completion of an unresolved callback. Enclosing rigid parameters and already
monomorphic callbacks remain valid inputs. The
[`callback constraint tests`](../../../../crates/veln-sema/src/tests/generic_local_scheme_aliases/callback_constraints.rs)
corroborate that distinction for bare, list, and record callbacks, including
failure-state preservation and independent later instances.

## Source basis and limits

The Rust Project's
[variance discussion in the Rustonomicon](https://doc.rust-lang.org/nomicon/subtyping.html#variance)
classifies function inputs as contravariant and function results as covariant.
Its function examples support the replacement interpretation used above.

Veln adopts that polarity, not Rust's type relation as a whole. Rust lifetime
subtyping and ownership do not determine joins or meets for Veln's nominal
ADTs and finite variant refinements. When Veln has no representable bounded
result, inference retains the existing explicit-context requirement instead of
importing another language's union, intersection, bottom, or lifetime rules.

The decision must be revisited if function assignment direction changes, if a
new type form adds another polarity boundary, or if Veln gains representable
join or meet results that remove the current explicit-context boundary.
