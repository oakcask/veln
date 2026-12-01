---
role: specification
authority: normative
update-when: The veln-language skill routes, published language-reference tools, or repository documentation authority change.
specification-coverage: usage=#usage; behavior=#routing-and-provenance; limits=#limits-and-failures
---

# Agent Language Routing

The `veln-language` skill separates published language guidance from work on
the repository. Its instructions guide agent decisions; they are not a
deterministically enforced client protocol.

## Usage

Use the skill for Veln language questions and repository implementation or
proposal work. Repository maintenance, including CI and agent tooling, follows
its own policies without requiring a language-reference lookup.

## Routing and provenance

Choose a route from the requested subject and action, rather than a vocabulary
of verbs or question forms.

| Request | Authority |
| --- | --- |
| How a Veln language feature behaves | Published language topics |
| How to represent an application using Veln | Published features, with design suggestions distinguished from documented facts |
| Where or how the parser is implemented | Current repository documentation and source |
| Inspect, test, or change implementation or proposal state | Current repository documentation and source |

For a language question, call `list_language_topics` and select relevant topics
from their titles and summaries. Read them with `read_doc` using the exact
listed URIs, and cite successfully read URIs. Select the language building
blocks needed to answer an application-design question even when no topic
names that application. Keep unverified APIs and performance properties
explicitly uncertain.

For repository work, read an explicitly named current documentation authority
directly, or start at `docs/README.md` and follow the relevant route. Current
implemented behavior belongs to `docs/specification/`; proposals describe
planned work under the proposal policy. The published language reference does
not establish what the current repository implements.

## Limits and failures

Read only the documentation needed for the task. There is no fixed number of
reads and no requirement to find a mathematically shortest link path.

If no relevant published topic exists, report that gap. If a published tool or
selected resource fails, report the failed operation and selected URI when
available. An unavailable tool is distinct from a failed read; a
`resource_not_found` response for a listed snapshot URI can indicate that the
server was replaced with a different snapshot. Do not invent a replacement
URI or substitute proposals or model memory for unavailable language facts.
Preserve earlier verified results and answer supported parts.

If no repository documentation route covers the task, report that gap. The
missing route ends documentation lookup, not otherwise authorized repository
maintenance.

## Verification

The MCP server tests in `crates/veln-mcp/src/server/tests/language_tools.rs`
exercise topic listing, exact document reads, unknown-URI rejection, and
retained language resources. `crates/veln-mcp/src/schema/tests.rs` checks
advertised tool schemas and accepted and rejected result shapes. Run
`bash scripts/agent-test -p veln-mcp language_tools` and
`bash scripts/agent-test -p veln-mcp schema::tests` for those boundaries.

The catalog generator and renderer are checked in
`tools/veln-repo-language-reference/src/tests.rs` and by the
[catalog freshness command](language-reference-catalog.md#verification).
These tests check executable product contracts; they do not establish that an
agent selects a relevant topic or follows an instruction.

Review routing quality with representative language, implementation,
application-design, missing-topic, and unavailable-tool requests. Inspect the
selected authority, cited URIs, and separation of facts from suggestions.
Record observed mistakes when evaluating a change; neither exact instruction
wording nor replaying authored actions proves model adherence.
