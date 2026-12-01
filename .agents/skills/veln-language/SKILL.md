---
name: veln-language
description: Use for Veln language questions and for inspecting or changing Veln implementation or proposal work through repository documentation. Excludes repository maintenance such as CI configuration and agent tooling.
---

# Veln Language Routing

Choose the route from the requested subject and action. Language usage
questions use the published reference; repository implementation and proposal
work use repository documentation. CI and agent tooling follow their own
repository policies without a language-documentation detour.

For language questions, call `list_language_topics`, select relevant titles
and summaries, and use `read_doc` with the exact listed URIs. Read only the
topics needed for the answer. Cite the successfully read URIs. For application
design, reason from verified language features and distinguish suggestions
from documented behavior.

For repository work, read an explicitly named current documentation authority
directly, or start at `docs/README.md` and follow the relevant route. Use
`docs/specification/` for implemented behavior and the proposal policy for
planned work; published resources do not establish repository implementation.

If no relevant topic or repository route exists, report that gap. If a
published tool or selected resource fails, report the operation and URI when
available, preserve earlier verified results, and answer only the supported
parts. Do not substitute model memory or proposals for missing language facts.

When maintaining these routes, read
[Agent Language Routing](../../../docs/specification/agent-language-routing.md).
