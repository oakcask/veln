---
role: proposal
update-when: The planned comment-preserving handler migration scope or acceptance conditions change.
---

# Multiple-handler Migration

Current formatter behavior is defined by the
[format specification](../specification/command-fmt.md) and the checked
`examples/specification/fmt/multiple-handler-expressions/` evidence. This
proposal covers only the remaining comment-preserving migration work.

## Remaining migration

Extend automatic migration to comments in:

- single-handler forms that require a terminated handler list;
- mixed short and terminated handler chains;
- handler forms with a block body; and
- handler forms whose terminal body is `begin`, `match`, or `if`.

For these forms, migration must preserve body, handler-entry,
grouping-delimiter, and trailing comment ownership. If ownership cannot be
preserved unambiguously, the formatter must retain the source form. Eligible
migration must preserve handler-entry order, expression value, context
evaluation order and count, scope, effects, dispatch, cleanup timing, and
provider identity.

## Acceptance evidence

Implementation is complete when checked formatter evidence covers successful
migration and ownership-preserving retention boundaries for every remaining
form above. Each migrated output must parse and produce identical bytes on a
second formatting pass. The parse-before-write gate must continue to leave
every selected file unchanged when any selected file has a parse diagnostic.

After those checks pass, remove this proposal and its Ready catalog entry. The
current specifications and executable examples must remain the authority for
the implemented behavior.
