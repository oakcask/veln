---
role: reference
authority: supporting
update-when: Compiler-owned Dict variance metadata or its assignment, context-free inference, constructor generic constraint inference, or ordinary generic-call constraint inference consumption, source-ADT variance composition, dictionary lookup equality, persistent dictionary updates, or widened-dictionary companion coverage changes.
---

# Dictionary Key Covariance

## Decision

Keep the key parameter of the compiler-owned immutable `Dict<K, V>` constructor
covariant at assignment boundaries, as specified by the current
[assignment compatibility rules](../../../specification/types.md#compatibility-and-limits).
In particular, a dictionary with a refined key type may be assigned to a
concrete expected dictionary whose key type is a wider type.

Compiler-owned variance metadata records both `Dict` parameters as covariant.
Source-ADT variance analysis selects that classification only for the
compiler-owned dictionary identity at its exact arity; it does not require a
finite ADT descriptor or infer covariance from the displayed name. This
metadata agrees with the established assignment rule and does not change
dictionary runtime behavior. Context-free inference uses the same
compiler-owned classification to join both arguments of same-constructor
dictionaries recursively. Each argument follows the current
[bounded join rules](../../../specification/types.md#bounded-joins-and-meets),
including retention of compatible unresolved contributions until a later
contribution selects a result. Constructor generic constraint inference also
uses that classification when a constructor payload template contains a type
parameter inside `Dict`. Both dictionary arguments preserve the incoming
constraint polarity because both parameters are covariant. This decision does
not give either argument a separate inference rule or make key arguments
invariant during context-free inference.

[Ordinary generic direct calls](../../../specification/types.md#inferred-generic-direct-calls)
reuse the same structural constraint traversal after argument admission. A
`Dict<K, V>` parameter therefore preserves the incoming polarity for both `K`
and `V`, rather than introducing a key-specific equality constraint. If the
required evaluation of that argument is refused, inference discards all of
its provisional bounds before solving, including contributions nested in the
key or value shape. Pending local initializers retain bounds from admitted
arguments for validation against a later concrete completion context under the
same type rules. This admission filter does not change dictionary variance,
assignment, or runtime semantics.

Source-ADT composition requires checked metadata with the constructor's
declared arity. For another source declaration, owner-aware lookup must resolve
one accessible constructor before its retained classifications can participate.
Registry construction replaces wrong-length internal metadata with invariant
classifications. An unavailable, inaccessible, or ambiguous nested constructor
also remains invariant instead of acquiring covariance from its displayed name.
The metadata is valid for the exact captured declaration payload. Package
identity, declaration identity, and generic arity do not justify reusing a
classification after the dependency bytes change. A retained dependency layer
therefore reuses its prepared classifications only for an equal capture and
derives them again from a changed capture. The current
[source-ADT parameter rules](../../../specification/types.md#source-adt-parameter-classifications)
own this behavior.

This decision depends on the lookup and update properties below. A backend or
container design that does not preserve those properties must not inherit this
classification merely because it exposes dictionary-shaped operations.

## Safety basis

JVM dictionary lookup uses the stored map's ordinary key equality. The
`dictGet` implementation in
`crates/veln-backend-jvm/src/runtime/collections.java.inc` calls `containsKey`
and `get` on that map. A dictionary does not retain a key-consuming comparator
or another callback specialized to the original, narrower key type. Querying a
widened dictionary with a value from the wider key type therefore cannot invoke
a consumer that only accepts the narrower type.

The same runtime implements `dictInsert` and `dictRemove` by copying the stored
map into a `LinkedHashMap`, applying the operation to that copy, and passing
the copy to `freezeMap`. An operation through a widened dictionary returns a
new immutable dictionary. It does not mutate the original dictionary through
an alias.

Together, ordinary stored-key equality and persistent copy-and-freeze updates
make wider-key lookup, insertion, and removal safe for the compiler-owned
immutable `Dict` constructor. The assignment changes only the static view of
the value; it does not add a comparator, alter stored entries, or expose
alias-visible mutation.

## Evidence and limits

The `widened_dictionary_operations_preserve_original_entries_and_order` test
in `crates/veln-stdlib/veln/prelude.test.veln` widens refined key and value
types. It queries present and absent keys, inserts and removes through the
widened value, and checks that the original entries and their iteration order
remain unchanged.

The package-shaped
[`dependency-source-adt-variance`](../../../../examples/specification/check/dependency-source-adt-variance/)
case and its
[`diagnostic companion`](../../../../examples/specification/check/dependency-source-adt-variance-diagnostics/)
distinguish a positive-only payload from a payload that makes the same generic
parameter invariant. The LSP dependency regression changes and restores those
payloads for one consumer, which checks that retained metadata follows the
captured bytes instead of the stable declaration identity.

This reasoning does not generalize to a container that retains a comparator or
another key-consuming callback specialized to its original key type. It also
does not generalize to a container that exposes mutation visible through an
alias. Such containers need their own variance analysis and remain invariant
unless an independent safety argument establishes another classification.
