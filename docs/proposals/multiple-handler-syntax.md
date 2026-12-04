---
role: proposal
update-when: Comment-preserving flattening of nested handler expressions or its checked formatter acceptance evidence changes.
---

# Multiple-handler Migration

The current [source-surface specification](../specification/source-surface.md)
defines the implemented terminated expression-body and block-body handler
lists. The [effects specification](../specification/effects.md) defines their
outermost-first ordered semantics, and the
[format specification](../specification/command-fmt.md) defines canonical
formatting for directly written lists and the implemented short, mixed-chain,
direct-`begin`, existing-block, and terminal delimited-`match` and conditional
migration.

The current format specification also defines comment-preserving migration for
short-only chains with an ordinary terminal expression. It also defines
unchanged-file preservation when a comment belongs to any handled-body
grouping delimiter that canonical formatting would remove, whether that
grouping directly wraps the body or occurs within a larger body expression.
It retains a leading terminal-body comment before that body and keeps an
ineligible outer terminated form together with its directly nested commented
short suffix. This proposal covers migration for the remaining comment-bearing
forms: single-handler lists whose comments need a terminated layout, mixed
short and terminated chains, block bodies, and terminal `begin`, `match`, and
`if` bodies.

## Automatic migration

The current [format specification](../specification/command-fmt.md) defines all
implemented comment-free migration and the implemented ordinary-expression
short-chain comment subset. Remaining migration should preserve comments in
mixed chains and in the excluded block and terminal-delimited forms without
crossing a statement, `defer`, function call, branch, or postfix operator.
Comments that need the list header or an entry line should keep a terminated
list even when only one handler remains.

Parentheses that only group the direct handled body may disappear. A comment
attached to a grouping or delimiter that would disappear prevents that local
rewrite unless the formatter can preserve the attachment. Body comments and
handler-entry comments must move with their source subjects. Formatting must
not discard or guess comment ownership.

A migrated chain must preserve entry order, context evaluation count and
scope, result value, effect inference, dispatch, cleanup timing, and provider
identity. Formatting the result again must produce identical bytes. The
formatter must preserve comment ownership while extending migration to the
remaining eligible forms.

## Acceptance evidence

Implementation is complete when checked formatter cases cover the remaining
comment-preserving single-handler, mixed, block-body, and terminal-delimited
inputs. Existing checked cases already cover unchanged-file preservation for
direct and nonleading handled-body grouping delimiters, migration of a body
comment through retained grouping, formatting a comment on required inner
grouping, retention of a leading body comment and an indivisible commented
mixed chain, and unchanged-file preservation when an ordinary handled body has
a multiline canonical layout. Those cases are current behavior rather than
part of the remaining migration.
The current parse-before-write gate must continue to leave every selected file
unchanged when any file has a parse diagnostic.

After those checks pass, remove this proposal and its Ready catalog entry. The
current specifications and executable examples must remain the authority for
the implemented behavior.

## Related work

Daan Leijen's
[Koka `with` statement](https://koka-lang.github.io/koka/doc/book.html#sec-with)
can flatten nested handler use by passing the remaining lexical scope. It
supports a flat presentation, but it is broader than Veln's named handler list.
Veln keeps an explicit handled body and does not add a general scope-passing
statement.

Koka's
[combining-handlers discussion](https://koka-lang.github.io/koka/doc/book.html#sec-combine)
shows that handler order can change composed results. That finding supports
preserving written order during migration. Veln's exact ordering and
result-preserving rules come from its existing nested-handler contract.
