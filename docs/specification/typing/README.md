---
role: specification
authority: normative
specification-coverage: usage=#running-the-check; behavior=#assignment-rules; limits=#scope-and-failures
update-when: The executable typing rules, resolved term shapes, rule IDs, fixture outcomes, projection format or local verification commands change.
---

# Executable typing model

The model checks a small part of [assignment compatibility](../types.md#compatibility-and-limits)
independently of the compiler. The prose defines Veln behavior. The rules and
fixtures test that reading of the prose; the Markdown view is a projection of
the rules, not independent evidence.

## Running the check

With Rust and SWI-Prolog installed, run the same check as `test--typing-specification`
from the repository root. It checks the fixtures, tests the projection and
prints the rule view. The second command compares compiler decisions:

```sh
node workflow-scripts/check-typing-executable.mjs
cargo run --locked -p veln-repo-typing-oracle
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

## Assignment rules

The [modeled features](type-terms.pl) are `int`, `string`, `unit`, the sample
`adt(owner(demo, states), 'State', [])`, its `'Ready'` and `'Closed'`
singletons and compiler-owned `adt(builtin, 'Option', [T])` over any modeled
`T`. Both operands must be in this domain before any rule applies.

| Rule ID | When assignment succeeds |
| --- | --- |
| `assign_refl` | The types are identical. |
| `assign_state_widen` | Either singleton of the sample `State` widens to its base. |
| `assign_option` | Both types are compiler-owned options and the actual argument is assignable to the expected argument. |

For example, `Option<State::Ready>` is assignable to `Option<State>` by
`assign_option` with premise `assign_state_widen`. Reversing the assignment
fails. No rule admits the base where a singleton is required.

### Bounded comparison

The [comparison](typing-comparison.pl) checks direct assignment on all 324
ordered pairs of the six non-option types above wrapped in zero, one or two
layers of `Option`. For each pair the compiler supplies its decision, not a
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

Labels are definition references. Row variables are `effect_var(Binder, Name)`
with a definition reference as binder. Field names, variant sets, label sets
and variable sets are strictly increasing in Prolog standard term order. Shape
checking does not resolve declarations or verify their arity or membership.

### Rule data and projection

Each [rule](type-relations.pl) is `rule(Id, Conclusion, Premises).` with a
unique stable ID matching `[a-z][a-z0-9_]*`. A rename removes an ID and adds
a new one. The conclusion and each element of the premise list must be
`assignable/2` terms. Variables are shared within one rule application and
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
  Each command has a ten-second limit and proof search uses a Prolog depth
  limit of 512.
- The comparison does not resolve names, type expressions or
  compare diagnostics. Passing fixtures and comparisons show finite agreement,
  not equivalence to the implementation or a proof for all inputs.
