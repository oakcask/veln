---
role: specification
authority: normative
update-when: The veln fmt command parsing gate, formatting behavior, source discovery behavior, write policy, or executable formatting evidence changes.
specification-coverage: usage=#format-command; behavior=#formatting-rules; limits=#limits-and-errors
---

# Format Command

Use `veln fmt [PATH ...]` to format selected source files. Selection follows
`check`. The command parses every selected file before writing any file. One
parse diagnostic makes the invocation fail and leaves every file unchanged.

## Formatting rules

The formatter deterministically formats imports, function signatures, contract
clauses, typed module `let` declarations, local `let` statements, tail
expressions, holes with `satisfy`, records, lists, calls, literals, paths,
prefix and binary operators, postfix `?`, and supported binary-schema primitive
compatibility spellings. Indentation is one tab per level: top-level items and
closing `end` lines use level zero, and function body lines use level one.

An `if` / `else if` chain keeps an omitted final `else` omitted. An explicit
`else` containing `()` remains explicit; formatting does not infer value
discard or synthesize a fallback. Branch headers and `else` / `end` delimiters
align; direct body lines use one additional tab. Body expressions, `let`, and
both `defer` forms are formatted directly, without adding a `begin` wrapper.
An explicit `begin` retains its own scope and closing `end`; its body is never
spliced into the implicit branch scope. Conditions, branch
values, branch boundaries, and closing delimiters retain their comment owners.
The [`direct-conditional-bodies`](../../examples/specification/fmt/direct-conditional-bodies/)
converges without changing bindings, effects, result capture, or cleanup timing;
its canonical output is also the direct-body runtime example's source.
The [conditional comment rules](#other-source-forms) below define when
formatting retains the complete file instead of changing comment ownership.

For an explicit import alias, the formatter writes `as alias` after the target
module path and before an optional `from "package"` source. Reformatting the
accepted declaration preserves that order and is idempotent. The
[source-surface specification](source-surface.md#usage-and-declaration-forms)
defines the accepted import syntax and malformed-clause boundary.

A module `let` declaration remains at indentation zero. The formatter writes
the declaration as `[pub] let name: Type = initializer`, applies the ordinary
type layout to its required annotation, and formats its initializer with the
ordinary expression rules. Multiline record and list input may become one
canonical line. Reformatting the result is idempotent.

The formatter writes one space on each side of `%` and preserves its
precedence and left associativity with `*` and `/`.

Generic ADT declarations and function types use their ordinary source
presentation. Inferred covariant, contravariant, invariant, and irrelevant
parameter classifications do not add declaration modifiers or replace the
written type name. Function input and result types retain the same `fn(...) ->
...` presentation regardless of the variance used during type checking.

For a function declaration binder list, the formatter preserves the declared
ordinary type-binder order and an optional final effect-row binder. It writes
one space after each comma, removes a trailing comma, and does not add spaces
inside the angle brackets. An effect-only list uses the same rules. The
[source-surface specification](source-surface.md#function-declaration-binders)
defines which binder lists the parser accepts.

A handler header places `for` between its formatted parameter list and nominal
effect path, followed by any retained-effect list. Reformatting that output is
idempotent and preserves the same effect path and retained effects.

A directly written terminated handler list that is not eligible for migration
keeps its body form and entry order. A terminal conditional can migrate even
without an enclosing handler, under the
[terminal-conditional rules](#terminal-conditional-comment-ownership).
An expression body begins on the `handle` header and retains any of its own multiline delimiters
before `with`. A block body begins on the next line.
Body lines and handler entries use one additional tab; `with` for a block and
the closing `end` align with `handle`. The formatter writes one entry per line,
writes commas only between entries, removes an input final comma, and preserves
comments attached to entries. A standalone comment before a block form's
`with` remains with the body, and a standalone comment before the terminating
`end` remains after the final entry. When a trailing body comment precedes the
closing parenthesis of the expression body, the formatter keeps an explicit
grouping pair and the comment inside it. If any grouping pair inside the
handled body owns that comment and formatting would remove the delimiter, the
complete file remains unchanged instead of reassigning the comment. This
applies both when the pair directly wraps the body and when it groups an
operand or call argument inside a larger body expression. When a
precedence-required inner grouping owns the sole comment trailing the final
body token, the formatter retains that grouping, adds the explicit outer body
grouping needed to keep the comment before `with`, and canonicalizes the
handler list. If another comment also occurs in that body, the complete file
remains unchanged instead of choosing a new attachment.
Formatting an emitted result again produces identical bytes.

The formatter migrates a comment-free chain of two or more directly nested
short handler expressions. It also migrates a directly nested chain that mixes
the short form with terminated expression-body handler lists. The complete
chain may span source lines and may use grouping parentheses, but its handled
body must format on one line unless it is one of the delimited cases below. For
a one-line body, the result is one terminated expression-body list whose
entries run from the outermost handler to the innermost handler; entries
already grouped in one list retain their written order. The migration preserves
the handled body and each handler context expression. Reformatting the migrated
result produces identical bytes.

The formatter also migrates a chain of two or more directly nested handler
forms, either short-only or mixed short and terminated expression-body forms,
when comments trail the ordinary terminal body or a handler application. A
single short handler with these comments also migrates to a terminated
expression-body list. A comment-free single short handler around an ordinary
expression remains short. The result keeps a body comment inside an explicit
grouping pair before `with` and keeps each handler-entry comment with that
entry after the entries move into outermost-to-innermost order. Existing list
entries retain their written order; a comment after an entry's comma stays
with that entry even when the output removes the final comma. Retained
grouping around the body does not take ownership from a comment on the body
expression. Comments on a grouping delimiter or another syntax token that
disappears during flattening make the complete file remain unchanged. This
includes comments on a mixed chain's `with` or terminated `end`. A comment on
an enclosing expression's separator also keeps the file unchanged for an
ordinary mixed chain or single short handler, so formatting cannot turn that
comment into a handler-entry comment on a later pass. An ordinary terminal
expression may retain its own multiline delimiters after migration; physical
line count does not turn it into a handler block body. A standalone comment
before the terminal body is not treated as a trailing body comment; the
complete file remains unchanged so the comment stays before its body
expression. The migration preserves the handled value and effects. Each
handler context keeps its evaluation order, evaluation count, lexical scope,
dispatch, provider identity, and cleanup timing. This comment-preserving
ordinary-expression subset excludes terminal `match` and `if` bodies. Terminal
`match` and `if` bodies use the comment-preserving block migrations below.
Terminal `begin` expressions and existing block bodies also support the block
migration below.

For example, this single short handler has both a body comment and an entry
comment:

```veln
fn both_comments() -> Int
  handle ((value() # body
  )) with outer() # entry
end
```

Formatting produces an expression-body list, not a block body. The body
comment remains inside the grouping before `with`, and the entry comment
remains after `outer()`:

```veln
fn both_comments() -> Int
	handle (value()  # body
	) with
		outer()  # entry
	end
end
```

In contrast, `handle (value()) # grouping delimiter` followed by
`with outer()` inside an enclosing grouping pair stays unchanged. That comment
belongs to a grouping delimiter, not to the `value()` call, so removing the
pair would change its owner.

When the terminal handled expression is a delimited multiline `match` or
`if ... else ... end`, the formatter emits one terminated block-body handler
list. The complete delimited expression is the block's sole expression. Its
delimiters, branch ownership, result, and effects remain unchanged. This migration accepts both
short-only and mixed short/terminated chains, including grouping parentheses.
A terminal conditional also accepts a single short handler or terminated
expression-body handler list. An independently nested handler chain inside a
match arm or conditional branch formats independently.
Handler contexts retain their outermost-first evaluation order and count,
provider identity, and cleanup timing. Reformatting the block keeps the
terminal expression's delimiters and produces identical bytes.

### Terminal conditional comment ownership

A terminal `if` also migrates with comments for a single short handler, a
terminated expression-body list, or a directly nested chain of either form.
The complete conditional remains the block's sole expression. Leading comments
on `if`, `else if`, `else`, branch values, and the closing `end` remain on those
subjects. Trailing comments on completed conditions, branch values, `else`,
and the conditional's `end` stay inside the conditional. Entry-leading and
entry-end/comma comments move with their entries in outermost-to-innermost
order; entries within an existing list retain their written order. Supported
comments inside retained branch expressions and contexts keep their owners.

For example, this single short handler:

```veln
fn conditional_comments() -> Int
  handle (if ready() # condition
    1 # then value
  else # fallback
    2
  end # conditional end
  ) with outer() # entry
end
```

formats as a block-body list:

```veln
fn conditional_comments() -> Int
	handle
		if ready()  # condition
			1  # then value
		else  # fallback
			2
		end  # conditional end
	with
		outer()  # entry
	end
end
```

A grouping-delimiter comment, a comment on a disappearing handler boundary,
an enclosing separator comment, or an unsupported internal owner keeps the
complete file byte-for-byte unchanged. This includes unrelated declarations
and the presence or absence of a final newline. The formatter never migrates
only a safe suffix of an ineligible direct chain.

Even a supported comment owner requires whole-file preservation if formatting
a condition, branch, or context argument would take another subject's comment
from the same physical line. For example, in `2 end end # conditional end`, a branch `begin`
must not turn the conditional's closing comment into a comment on `2`. A branch
and a following context sharing a source line must likewise keep their distinct
owners. Sharing a line without such a conflict does not by itself prevent
migration. The same rule applies between context arguments: in
`3 end, begin # second context header`, rendering the first `begin` must not
move the second `begin`'s header comment onto `3`. Putting `3` on its own line
avoids this conflict even when `end, begin` still share a line. All entries in
the chain are checked, including outer entries merged into an existing
sole-conditional handler block.

A context closing-`end` comment cannot migrate if entry formatting would move
it outside its `begin`. This includes a `begin` inside a call or collection,
or in a nested handler's context arguments. A terminated handler shields a
closing comment inside its block body, but not inside its entries' context
arguments. These checks cover every entry in the complete chain, including
outer short handlers or terminated expression-body lists merged into an
existing sole-conditional handler block. An unsafe context in either an outer
entry or an existing block entry keeps the complete file unchanged. A candidate
whose context layout is invalid in the destination also keeps the file unchanged.

A handler block already containing only that conditional uses the same
conditional, entry, and context ownership checks on subsequent passes. Its own
`with` and closing `end` remain retained boundaries. These rules also apply in
nominal handler operation bodies. They do not enable arbitrary comments on conditionals inside `begin`, body statements, or other
expressions. Independent branch chains keep their own boundaries; they do not
merge into the enclosing list. Nested matches retain their independent rewrite
boundaries. The value, scope, context-evaluation order and count, effects,
dispatch, provider identity, and cleanup guarantees of the comment-free
terminal-conditional migration apply unchanged.

### Terminal match comment ownership

A terminal `match` chain also migrates with comments when it contains at least
two directly nested handler forms, either short-only or mixed short and
terminated expression-body lists. The result retains the complete `match` as
the block's sole expression, including a boolean match that would otherwise
format as `if`. Leading comments on the match or an arm pattern, trailing
comments on the completed scrutinee or arm value, and leading or trailing
comments on the match's closing `end` keep those subjects. Supported comments
inside retained body expressions and handler contexts remain inside those
expressions. Leading entry comments and entry-end/comma comments move with
their entries in outermost-to-innermost order; entries within an existing list
retain their written order.

For example, formatting this short-only chain:

```veln
fn match_comments() -> Int
  handle (handle (match value()
    0 => 1 # arm value
    _ => 2
  end) with inner() # inner entry
  ) with outer() # outer entry
end
```

produces a block-body list without moving the arm comment to an entry:

```veln
fn match_comments() -> Int
	handle
		match value()
			0 => 1  # arm value
			_ => 2
		end
	with
		outer(),  # outer entry
		inner()  # inner entry
	end
end
```

A comment on a grouping delimiter, a disappearing handler header, `with`, or
terminated `end`, or an enclosing separator prevents this migration. Unsupported
internal comment owners also prevent migration. In a handler context, a trailing
comment on a `begin` closing `end` also prevents migration if entry formatting
would move it outside that `begin`. This includes a `begin` inside a call or
collection, or in a nested handler's context arguments. Supported header and
body-line comments do not prevent migration. A `begin` inside a terminated
handler context's block body can retain its closing comment inside that body.
For unsupported owners, the complete file remains
byte-for-byte unchanged, rather than moving a comment to an entry or the new
`with`. Eligibility applies to the complete direct chain, not just an eligible
suffix. Independently nested arm chains retain their own expression boundaries.
The value, scope, effects, context-evaluation, dispatch, provider-identity, and
cleanup guarantees of the comment-free terminal-match migration apply here too.
This does not extend migration to a single handler around `match` or to a
chain made only of terminated expression-body lists. A commented boolean match
inside the scrutinee, an arm value, or a handler context still has its own
rewrite boundary. If that inner match would require a comment-moving rewrite,
the complete file remains unchanged; retaining the terminal match does not
authorize rewriting the inner one.

For example, this chain stays unchanged because the context's closing `end`
comment must not become a comment after the `outer(...)` entry:

```veln
fn context_boundary() -> Int
  handle (handle (match true
    true => 1 # arm value
    false => 2
  end) with inner()) with outer(begin
    11
  end # context closing end
  )
end
```

The same retention boundary applies if the inner short handler is replaced by
a terminated expression-body list. Retention includes unrelated declarations
and preserves the presence or absence of a final newline.

An existing handler block whose sole body expression is `match` checks comment
ownership across the complete handler, including its entries and context
expressions. Retaining the match delimiters does not authorize moving an
unsupported entry or context comment to the enclosing block. An unsupported
owner keeps the complete file byte-for-byte unchanged, including unrelated
declarations and the presence or absence of a final newline. The existing
block retains its own `with` and closing `end`; supported comments on those
retained boundaries do not prevent canonical formatting.
When outer handler forms merge into such a block, ownership checks also cover
all moved entries and their context expressions. An unsupported owner in an
outer context keeps the complete file unchanged even if the inner block is
safe on its own. Only the existing inner block's `with` and closing `end` are
retained boundaries; comments on disappearing outer boundaries prevent
migration.

These migration and retention rules apply in function bodies, module-value
initializers, and nominal handler operation bodies. A safe commented terminal
match chain in an operation body migrates normally. If an independently nested
match requires retention, the entire file stays unchanged, including unrelated
declarations and the presence or absence of a final newline. A comment on that
inner match's closing `end` does not authorize replacing it with an `if`.

The checked
`examples/specification/fmt/multiple-handler-expressions/` case verifies
successful comment migration and whole-file retention through two formatting
passes.

### Terminal begin and existing block bodies

The formatter also migrates a comment-free directly nested chain when its
innermost handled body is `begin Body end`, or when its innermost handler
already has a block body. The result is one terminated block-body list. The
chain must contain at least two directly nested handler forms. A single handler
form around `begin Body end` retains the single-expression form, including when
that form contains multiple entries. The explicit body remains
a block, including when it contains one expression, so its lexical and cleanup
boundary is unchanged. Handler entries run from the
outermost handler to the innermost handler, including the entries from an
existing inner list. Context expressions keep their evaluation count and
order. The migrated body keeps its result, effects, and cleanup timing.
If a propagated failure exits the migrated body, cleanup observes the same
handler scopes and runs in the same order as it does for the nested input.
Reformatting the result produces identical bytes.

A direct chain ending in `begin Body end` also migrates with comments when
it contains at least two handler forms. Short forms, terminated expression-body
lists, and mixtures use the same outermost-to-innermost entry order. Entries
within each existing list retain their written order. Leading and trailing
body-line comments stay with their body lines. Leading entry comments and
comments on an entry or its comma move with that entry, including when the
output removes its final comma. A comment on a later sibling expression stays
outside the moved entries. The result keeps an explicit handler block even
when the `begin` body contains only one expression.

For example, a body with only one expression still migrates to a block:

```veln
fn body_comments_only() -> Int
  handle (handle begin
    # leading single body
    1 # trailing single body
  end with inner()) with outer()
end
```

Formatting keeps both comments on that body expression and orders the entries
from outermost to innermost:

```veln
fn body_comments_only() -> Int
	handle
		# leading single body
		1  # trailing single body
	with
		outer(),
		inner()
	end
end
```

Comments on the disappearing `begin` header or closing `end` cannot become
comments on the new handler block's header or `with`. This includes standalone
comments immediately before the `begin` expression's `end`. Comments on
chain headers, `with`, terminated `end`, grouping delimiters, or an enclosing
separator also prevent migration. In these cases the complete file remains
byte-for-byte unchanged, including unrelated formatting. Eligibility applies
to the complete direct chain; an eligible suffix does not migrate on its own.
Calls, branches, statements, `defer`, and postfix operators retain the independent
expression boundaries described below. A single handler around `begin` keeps
its expression form, even with multiple entries or a single body expression.
The scope, value, effects, context evaluation, dispatch, provider identity, and
cleanup guarantees of the comment-free block migration also apply here.

A chain of two or more directly nested handler forms whose innermost handler
already has a block body also migrates with comments. Outer forms may be short
handlers, terminated expression-body lists, or a mixture of both. The result
keeps the existing block even when it contains only one expression. Entries move in
outermost-to-innermost order and retain the order within each existing list.
Leading and trailing body-line comments remain with their body lines. A
standalone comment before the block's `with` remains after the body, and a
standalone comment before the innermost handler's `end` remains after the final
entry. Moving an outer entry from the same source line as that `end` does not
move these closing comments with it. Standalone comments before a body line
following the complete chain remain before that line, outside the migrated
handler. Leading entry comments and comments on an entry or its comma move
with that entry, including when the final comma is removed. A multiline
`begin` in a handler context retains comments on its header and body lines
with those subjects.

An outer entry can share a source line with a later call argument, list item,
record field, or dictionary entry outside the chain. A comment on that later
element stays with that element rather than moving with the handler entry.
Such a comment does not prevent an otherwise eligible migration. It differs
from a comment on the chain's enclosing separator, which requires whole-file
preservation as described below.

For example, formatting this short-over-block chain:

```veln
fn block_chain() -> Int
  handle (handle
    1 # body
  with
    inner(), # inner entry
    # after entries
  end) with outer() # outer entry
end
```

produces one block-body list:

```veln
fn block_chain() -> Int
	handle
		1  # body
	with
		outer(),  # outer entry
		inner()  # inner entry
		# after entries
	end
end
```

### Block-chain comment ownership

Comment-preserving block-chain migration requires supported comment subjects
inside the body as well as on the moved entries. Body-line, completed-argument,
and retained cleanup-boundary comments keep their subjects. Merely occurring
inside the body's delimiters does not make an internal comment eligible.
The dedicated [terminal-conditional rules](#terminal-conditional-comment-ownership)
allow supported branch and boundary comments when migrating an expression-body
handler around `if`, or when reformatting its resulting block. They do not
relax the general block-chain rules below.
The following unsupported subjects keep the complete file byte-for-byte
unchanged instead of moving the comment to a completed entry or an enclosing
handler or function boundary:

| Comment subject | Retention boundary |
| --- | --- |
| A branch value or `else` boundary inside an `if` | The comment remains inside the conditional. |
| A leading comment on a `match` arm's pattern | The comment remains before that pattern. |
| A nested handler entry's opening argument delimiter, or a standalone comment before its closing argument delimiter | The comment remains on that delimiter boundary, not on the completed entry. |
| A closing boundary inside a grouped nested handler | The comment remains inside that grouping. |

A body expression containing a continued `begin` also keeps the file unchanged
when a later internal token owns a trailing comment. For example, in
`wrap(begin ... end, begin # later header` followed by the second body and
`end)`, the later header comment must not become a comment after the completed
call. A trailing comment on the completed body expression itself does not
introduce that competing internal owner.

These rules apply to both terminal `begin` chains and chains ending in an
existing handler block, and to bodies of retained `begin` contexts. Nesting
inside statements, `defer`, or other expressions does not make unsupported
subjects eligible. An uncommented conditional, match, or nested handler does
not itself prevent migration alongside supported body-line and entry comments.
The complete direct chain remains nested when an outer form has an unsupported
body comment; an otherwise eligible suffix does not migrate separately.

During comment-preserving block-chain migration, comments inside an entry
must have a supported owner. Comments on the handler name or opening argument
delimiter, or standalone comments before its closing argument delimiter, keep
the complete file byte-for-byte unchanged. They do not become comments on
`with`, another entry, or the enclosing block. Leading entry comments,
entry-end/comma comments, and supported context-expression comments still
migrate with their subjects. This boundary applies both to terminal `begin`
chains and to chains ending in an existing handler block.
For example, replacing `outer()` in the preceding terminal-`begin` example
with `outer( # outer arguments` followed by a newline and `)` prevents
migration. That comment belongs to the opening argument delimiter, not to the
completed entry. The formatter retains the entire input file, rather than
moving the comment to the new `with` or merely leaving the handler chain nested
while formatting unrelated text.

A comment on a completed context argument or its comma can migrate with that
argument. A completed call retains its trailing comment inside the handler's
argument delimiters even when the call contains `begin`. Likewise, a comment
on a nested handler entry inside a context stays with that nested entry.
Neither comment becomes a trailing comment on the enclosing handler entry.

A terminated handler inside a context may keep either an expression body or a
block body. Its leading entry comments and entry-end/comma comments remain on
its own entries, not on the enclosing entry that moves into the flattened list.
For a retained block body, leading and trailing body-line comments and standalone
comments before its `with` remain with that body. A standalone comment before
the retained handler's `end` stays after its final entry. These supported owners
do not prevent the enclosing chain from migrating, whether it ends in `begin`
or an existing handler block. Unsupported internal owners, including nested
entry-delimiter and grouped closing-boundary comments, still require whole-file
preservation under the rules above.

An ungrouped retained `begin` context also supports its own header,
body-line, and closing-boundary comments. Comments inside a grouped `begin`
context keep the file unchanged. Other comments inside a context keep the file
unchanged when the formatter cannot preserve their subjects. This includes a
standalone comment before a context argument and comments on a nested empty
call's opening or closing delimiter.

A context must also remain valid in the destination handler list. A comment on
a completed nested call can stay between that call and the handler's closing
argument delimiter. In contrast, a comment inside a nested call or collection
can require an argument newline that is not accepted in the destination list.
When the candidate layout has a parse diagnostic, the complete file remains
byte-for-byte unchanged, including unrelated formatting. The formatter does
not add arguments or scope boundaries to make such a context migrate. Safe
multiline contexts, including a call containing a delimited `begin`, can still
migrate.

This migration does not reinterpret comments on grouping delimiters or the
chain's handler headers, `with`, or closing `end` tokens as body or entry
comments. Such comments keep the complete file unchanged. A standalone comment
before an outer list's `end`, or a comment on an enclosing separator, also keeps
the file unchanged: removing that boundary would not preserve its attachment. No directly nested
suffix migrates separately. Independently nested expressions inside the block
retain their ordinary formatting and migration boundaries. The migrated block
preserves its result, lexical scope, effects, context evaluation order and
count, dispatch, provider identity, and cleanup timing on both normal completion
and propagated failure. Formatting the result again produces identical bytes.
These existing-block rules do not authorize arbitrary comments inside a nested
`match` or `if`. Terminal `match` chains use the dedicated ownership-preserving
migration above. Direct terminal `if` expressions use their own
comment-preserving path above, without extending the general block-chain
ownership rules to conditionals inside other body lines.

### Direct-chain boundaries

During one formatting pass, the formatter leaves the chain nested if it has
comments outside the comment-preserving subset above, has a multiline
expression body other than the terminal forms above, or reaches another handler
only through a statement, `defer`, call, branch, or postfix operator. A `begin` is eligible only as the
direct terminal body, and a handled block is eligible only as the innermost
directly nested handler. An ineligible comment-free multiline chain keeps a
canonical multiline nested form that is byte-identical on a second pass.
Eligibility applies to the complete directly nested chain:
when an outer form is ineligible, no directly nested suffix of that chain
migrates on its own. This includes a comment-bearing short suffix inside an
ineligible terminated outer form; the suffix remains nested and its comments
stay with their source subjects. A statement, `defer`, call, branch, or postfix
operator ends that direct chain, so an eligible chain inside the independent
expression may migrate without changing the ineligible outer form.
If flattening one or more chains would make the output exceed the parser's
cleanup-nesting limit, the formatter preserves the file unchanged instead of
writing source that a later command cannot parse.

### Other source forms

In structurally recognized variant-refinement type text, the formatter writes
one space on each side of `|`. It preserves the written alternative order,
duplicate alternatives, base qualification, and type-argument content. It
formats type arguments recursively: angle brackets have no adjacent inner
spaces, commas have no preceding space and one following space, and nested
generic arguments use the same rules at a refinement boundary. A malformed pipe
that is not part of a complete structural union is not normalized as a union;
in particular, `|>` remains one pipeline token during recovery. Nested generic
and explicit-call type arguments retain the closing angle brackets required by
each level. If a refinement has a surplus closing angle bracket, formatting
preserves it so a subsequent parse reports the same malformed boundary.

`begin` expressions and block `defer` statements use one additional tab for
each nested body and align their closing `end` with the form's header. They
retain header, body, and closing-delimiter comments. Short `defer Expr` keeps
the expression opener on the `defer` line, even for a multiline `begin`, `if`,
or `match` operand; its expression uses the ordinary tab-indented layout and
retains its comments. Both deferred forms are canonical: formatting neither
expands a short operand nor collapses a block, including empty or
single-expression blocks. An explicit `begin` operand and its closing `end`
remain explicit. Formatting twice produces the same bytes; the
paired defer format case at `examples/specification/fmt/paired-defer/`
checks these boundaries and comment attachment. The
[`multiline operand case`](../../examples/specification/fmt/paired-defer-multiline/)
checks call and grouped operands in nested body positions. The ordinary
parse-before-write gate also applies to malformed short operands.

Conditions and branches of an `if` are independent comment subjects, whether
the conditional is a direct body expression, a short deferred operand, inside
a deferred block, or embedded in a call. A comment on a branch's explicit
`begin` closing `end` stays there, not on the conditional's closing `end`.
Continuation comments within a branch still follow that branch's ordinary
expression rules. If formatting a condition or branch would take another
subject's comment from the same physical line, the complete file remains
byte-for-byte unchanged, including unrelated declarations and the presence or
absence of a final newline. Repeating formatting retains those bytes again.

The same whole-file retention applies when an ordinary renderer cannot keep
the internal comment owners of a `match` nested in a condition or branch.
This includes header and arm-result comments in a non-boolean match, even
when no match-to-conditional rewrite would occur. It also applies when the
conditional is a call argument, with either an omitted or explicit fallback.
A comment-free nested match does not itself require retention.

The focused
[`cleanup formatting tests`](../../crates/veln-syntax/src/tests/deferred_cleanup/formatting.rs)
check exact output and whole-file retention for these independent subjects.

Outside the whole-file retention boundaries above,
a comment following the closing `end` of an embedded `begin` moves after the
complete call, collection, record, postfix, decode, or binary expression that
continues from that `begin`. In particular, this continuation rule does not
make a context closing-`end` comment eligible for terminal-match or terminal-if
migration.

A `match` line uses its parent indentation; arms use one deeper level and its
closing `end` aligns with the `match`. Normally, a two-arm boolean match becomes
`if`/`else`; a false continuation becomes `else if`. A boolean match
against string, integer, float, or unit literals becomes a literal `match`
with a wildcard fallback. The formatter keeps the `match` delimiters when the
match is the sole expression of a directly formatted handled block, or when
the nested-handler migration above produces that block from a direct terminal
match. This delimiter retention also applies when that sole match has
comments, provided their owners can be retained under the terminal-match
ownership rules above. The match stays a `match`, its comments keep their
subjects, and formatting the block again produces identical bytes.

Keeping the match delimiters does not by itself retain grouping delimiters
inside its scrutinee or arm values. In an already written handled block whose
sole expression is a match, an unsupported comment owner keeps the complete
file byte-for-byte unchanged. This applies to both boolean and non-boolean
matches. For example, `true => (1) # grouping` attaches the comment to the
closing parenthesis, not to the arm value. Similarly, `match (1) # grouping`
attaches it to the scrutinee's closing parenthesis. If formatting would remove
that pair, the formatter retains the entire input, including unrelated
unformatted declarations and the presence or absence of a final newline.
Supported comments on the completed scrutinee, arm values, match boundaries,
and handler entries still allow canonical formatting; comments alone do not
require preservation.

Outside these delimiter-retaining positions, comments inside a match that
would otherwise rewrite to `if` or a literal match keep the complete file
byte-for-byte unchanged.

Standalone comments attach to the next parsed source line and receive that
line's indentation. Comment-only lines do not interrupt declarations. Trailing
comments stay with their source subject. A comment after an `if` or `else if`
condition remains on that condition line before the branch body. A call or
collection writes the comma or closing delimiter needed by a commented child
without placing that syntax behind the line comment. A closing call or
collection delimiter may move to the next line so a comment owned by its final
child remains inside that child. A field access or postfix operator that
continues from the collection remains after the moved closing delimiter.
Expanding a multiline handler expression does not
consume a trailing comment from a later sibling expression, including the next
function-body expression, call argument, list item, record field, or dictionary
entry. A comment owned by the enclosing call remains outside its argument.
When the whole-file retention boundaries above do not apply and a terminated
inner handler's closing `end` owns a trailing comment, the formatter groups that
inner handler so the comment remains immediately after the `end` before the
outer handler or enclosing expression continues.
Slash-prefixed comment-like text is not migrated.

## Limits and errors

The parse gate applies to the complete selected set; semantic analysis is not
a formatting gate. Formatting a module `let` declaration does not validate its
semantics. A malformed Float candidate, or an accepted Float value that rounds
to infinity or rounds from nonzero to zero, reports the parse diagnostic specified under
[Float literals](source-surface.md#float-literals), so no selected file is
written. The shared
[command-analysis specification](command-analysis.md)
owns that boundary. An incomplete conditional header or branch-local operand
at end of input also fails the parse gate. This includes an unfinished
branch-local `satisfy` clause and a `perform` operand in a `let` or short
`defer`. A final newline is not required to report the syntax error. The
command exits with status 1, reports syntax diagnostics and the related conditional-opener note, and leaves
every selected file byte-for-byte unchanged, including any file that would
otherwise need formatting. The
[diagnostic contract](diagnostics-json.md#diagnostic-families) defines the
end-of-input spans and the missing header, body, path, or delimiter diagnostics.

Whole-file preservation during handler migration is not an input parse failure.
If a comment-preserving block-chain migration candidate has a parse diagnostic,
the formatter retains that file's original bytes rather than reporting the candidate's
diagnostic. Other selected files still receive their ordinary formatting. If
all selected inputs parse and writing succeeds, the command exits successfully
with empty stdout and stderr, including when a file is retained. Repeating the
command on the retained file leaves its bytes unchanged again.

After the parse gate, files are written sequentially. A filesystem write error
fails the command but does not roll back earlier successful writes.

## References

The CLI selection and write gate are implemented in
`crates/veln-cli/src/commands/fmt.rs`. The
[`direct-body parse gate`](../../examples/specification/fmt/direct-conditional-parse-gate/)
and [`end-of-input parse gate`](../../examples/specification/fmt/direct-conditional-eof-parse-gate/)
examples check human related context and unchanged bytes for both a valid file
needing formatting and an invalid conditional in the same invocation. Parser
regressions in
[`direct_conditional_bodies.rs`](../../crates/veln-syntax/src/tests/direct_conditional_bodies.rs)
check representative incomplete headers at actual end of input, diagnostic spans,
conditional-opener notes, and lossless tokens. The
[`perform parse gate`](../../examples/specification/fmt/direct-conditional-perform-eof-parse-gate/)
checks the same CLI contract for an unfinished branch-local operand without a
final newline. The focused
[`perform recovery tests`](../../crates/veln-syntax/src/tests/direct_conditional_perform_recovery.rs)
check path and argument boundaries at actual end of input, preservation of
sibling bodies and following declarations, and valid nested arguments.

Direct-chain migration is implemented in
[`handle_chains.rs`](../../crates/veln-syntax/src/format/expressions/handle_chains.rs);
[`block_comment_ownership.rs`](../../crates/veln-syntax/src/format/source_layout/block_comment_ownership.rs)
checks retained comment owners for existing-block, terminal-`begin`, and
terminal-`match` and terminal-`if` chains, and for a match or conditional
already written as the sole expression of a handled block.
[`if_child_comment_ownership.rs`](../../crates/veln-syntax/src/format/source_layout/if_child_comment_ownership.rs)
checks for competing same-line comment owners and unsupported nested match
comments when formatting conditions and branches, including in an already
written conditional handler block. The
[`conditional formatting example`](../../examples/specification/fmt/unit-conditionals/)
checks canonical nesting, explicit scopes, both fallback spellings, whole-file
retention of unsupported match comments, and second-pass stability. Its
canonical program is also exercised by the
[`conditional execution example`](../../examples/specification/run/unit-conditionals/).
The checked
[`explicit-import-alias`](../../examples/specification/fmt/explicit-import-alias/)
case covers alias placement and idempotence. Formatter golden tests cover
precedence, comments, schema spellings, multi-file atomicity, and other
idempotence boundaries. The checked
[`variance-presentation`](../../examples/specification/fmt/variance-presentation/)
case covers stable generic ADT and function type presentation for all four
inferred parameter classifications. The checked
[`generic-function-declaration-binders`](../../examples/specification/fmt/generic-function-declaration-binders/)
case covers ordinary and effect declaration binders, trailing-comma removal,
and idempotence. The checked
[`multiple-handler-expressions`](../../examples/specification/fmt/multiple-handler-expressions/)
case covers handler-list formatting, nested-chain migration, comment ownership,
terminal-match and terminal-conditional block migration, explicit block
preservation, direct and nonleading grouping-delimiter comment preservation,
retained leading body comments, comment-preserving single-short and mixed-chain
migration, comment-preserving existing-block, terminal-`begin`, and
terminal-`match` and terminal-`if` chain migration,
indivisible retention boundaries, migration of an ordinary handled body with a multiline canonical layout, and idempotence through two command
passes. The checked
[`all-or-nothing`](../../examples/specification/fmt/all-or-nothing/) case puts a
valid earlier file before an invalid later file and verifies that the parse
gate leaves both unchanged.
Focused formatter and CLI tests cover the migration boundaries, context order,
result preservation, cleanup on normal and propagated-failure paths, and the
comment-preservation rules above. They reparse the first output, compare syntax
ownership where formatting moves delimiters, execute nested and migrated forms
where behavior is observable, and require byte-identical output on the second
pass.

The focused
[`commented_if_migration.rs`](../../crates/veln-syntax/src/tests/effects_and_handlers/commented_if_migration.rs)
regressions compare conditional, branch, entry, context, and sibling comment
subjects, reparse migrated outputs, and require second-pass byte stability.
The checked
[`conditional migration example`](../../examples/specification/fmt/multiple-handler-expressions/migrated_commented_ifs.veln)
covers single-short, terminated-list, and mixed-chain input. The adjacent
retained conditional examples verify whole-file preservation for grouping,
handler-boundary, context, and separator owners, including absent final
newlines. The CLI
[`terminal-handler execution test`](../../crates/veln-cli/tests/check_json/fmt/terminal_handler_execution.rs)
compares nested and migrated conditional forms with and without comments. Its
trace observes context order, one condition evaluation under the active inner
handler, independent branch dispatch, result values, and scoped cleanup on
success and failure-result paths.

The focused
[`commented_match_migration.rs`](../../crates/veln-syntax/src/tests/effects_and_handlers/commented_match_migration.rs)
regressions check terminal-match comment subjects, whole-file retention for
disappearing owners and invalid destination layouts, and independent rewrite
boundaries in arm values and handler contexts. They also verify sibling-comment
ownership and token-delimited migration without leading indentation. For an
already written handled block whose sole expression is a match, they verify
whole-file retention of unsupported owners in the scrutinee, arm values,
entries, and nested context expressions, for boolean and non-boolean matches,
with and without a final newline. Positive controls check canonical formatting
with supported comments on the existing handler's retained boundaries.
They also check independent rewrite boundaries in nominal handler
operation bodies, with a successful commented terminal-match migration as a
control. Context closing-`end` checks cover short-only and mixed chains, nested
context arguments, and whole-file retention with and without a final newline.
Positive controls cover safe context header and body comments and a closing
comment inside a retained terminated handler's block body. When outer forms
merge into an existing match block, the regressions also compare comment
subjects across the full merged chain, including outer contexts and disappearing
boundaries. Safe short-over-block and list-over-block inputs remain positive
migration controls.
The checked formatting case also covers these retention boundaries
and canonical formatting of supported comments in an existing block. Its
[`operation-body example`](../../examples/specification/fmt/multiple-handler-expressions/retained_operation_match_rewrite.veln)
verifies whole-file retention when a nested boolean match's closing `end` owns
a comment, including unrelated unformatted declarations, through both CLI
passes.

The focused
[`commented_begin_migration.rs`](../../crates/veln-syntax/src/tests/effects_and_handlers/commented_begin_migration.rs)
regressions compare body and entry comment subjects for short, terminated-list,
and mixed terminal-`begin` chains. They also check token-delimited ownership
without leading indentation and whole-file retention for disappearing boundaries.
The checked
[`conditional-body comment example`](../../examples/specification/fmt/multiple-handler-expressions/retained_conditional_body_comments.veln)
verifies whole-file retention for branch-value and `else`-boundary comments in
short, terminated-list, and mixed terminal-`begin` chains, including unrelated
unformatted text and the absence of a final newline. The shared block-chain
regressions also cover commented conditionals nested in statements and retained
`begin` contexts, and successful migration with an uncommented conditional.
The checked
[`match-body owner example`](../../examples/specification/fmt/multiple-handler-expressions/retained_body_match_owners.veln)
and
[`nested-handler owner example`](../../examples/specification/fmt/multiple-handler-expressions/retained_body_handler_owners.veln)
verify silent, repeated whole-file retention of unsupported internal owners,
including unrelated unformatted text and no final newline. The
[`body-continuation example`](../../examples/specification/fmt/multiple-handler-expressions/retained_body_continuation_owners.veln)
also checks retention when a sibling header competes with a `begin`
continuation for the same source line. The focused regressions compare those comment subjects across short, terminated-list, and
mixed chains, existing blocks, and retained contexts. Positive controls keep
migrating supported body-line comments around uncommented matches and nested
handlers.
The focused
[`commented_entry_ownership.rs`](../../crates/veln-syntax/src/tests/effects_and_handlers/commented_entry_ownership.rs)
regressions verify whole-file retention for unsupported entry and context comment
owners in both terminal-`begin` and existing-block chains, including unrelated
text and inputs without a final newline. The checked handler examples cover
entry-name, argument-delimiter, and context-comment retention through the CLI.

The focused
[`commented_block_migration.rs`](../../crates/veln-syntax/src/tests/effects_and_handlers/commented_block_migration.rs)
regressions compare comment subjects before and after migration, including
closing comments when an outer entry originally shares the inner `end` line
and leading comments on body lines following the chain. They also verify that
comments on later call arguments, list items, record fields, and dictionary
entries stay outside moved handler entries, while multiline context-header
and body-line comments retain their subjects. The checked existing-block migration examples
include later call and list elements that share a source line with an outer
entry, with a multiline context in the list example.

The focused
[`commented_context_migration.rs`](../../crates/veln-syntax/src/tests/effects_and_handlers/commented_context_migration.rs)
regressions cover destination validity for nested calls and collections,
whole-file retention including unrelated expressions, and safe multiline
contexts that preserve argument structure and comment ownership while migrating.
The checked
[`context-continuation example`](../../examples/specification/fmt/multiple-handler-expressions/migrated_context_continuation_owners.veln)
shows that completed-call and nested-entry comments retain their subjects when
the context contains `begin`. It also covers retained terminated expression-body
and block-body handlers, including their entry, body-line, and closing-boundary
comments. The focused regressions check these owners in terminal-`begin` and
existing-block migrations, including input without leading indentation. They
also distinguish these comments from a comment on the actual closing `end` of a
retained `begin`, which uses the continuation rule above.
The checked handler examples include both retained and migrated nested-call
contexts. The CLI formatter tests in
`crates/veln-cli/tests/check_json/fmt.rs` verify successful, silent, byte-preserving
repeat formatting of the retained context example.
