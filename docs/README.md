---
role: routing
update-when: A documentation route is added, moved, reclassified, or no longer answers the routed task.
---

# Veln Design Notes

This directory routes durable design notes for the experimental Veln
implementation. Start here, open one route, and stop at the smallest page that
answers the task. Use [navigation.md](navigation.md) only when the first route
is not obvious.

## Read First

- Current language behavior:
  [specification/README.md](specification/README.md).
- Planned or accepted proposal work:
  [proposals/README.md](proposals/README.md).
- Rationale, source support, and repository policy:
  [reference/README.md](reference/README.md).

## Choose One Task

- Change implemented language behavior:
  [specification/topic-map.md](specification/topic-map.md).
- Promote proposal work into implemented behavior:
  [proposals/README.md](proposals/README.md), then the matching
  specification page.
- Update compiler diagnostics or their human related notes:
  [specification/diagnostics-json.md](specification/diagnostics-json.md).
- Update human `veln run` output or runtime errors:
  [Run: Human output and errors](specification/command-run.md#human-output-and-errors).
- Update how human `veln test` output reports runtime failures:
  [Test: Gates and failures](specification/command-test.md#gates-and-failures).
- Update command JSON behavior:
  [specification/json-output.md](specification/json-output.md).
- Update LSP diagnostic projection or editor behavior:
  [specification/editor-support.md](specification/editor-support.md).
- Update MCP workspace selection, saved diagnostics, saved navigation,
  resources, or tool schemas:
  [specification/mcp.md](specification/mcp.md).
- Update agent routing between published language topics and repository work:
  [specification/agent-language-routing.md](specification/agent-language-routing.md).
- Check rationale behind current behavior:
  [specification/source-decisions.md](specification/source-decisions.md).
- Author or maintain documentation:
  [reference/documentation-authoring.md](reference/documentation-authoring.md),
  then the README for the affected directory.
- Check a documentation route that is not listed here:
  [navigation.md](navigation.md).

## Stop Rule

- Stop at the first short page that answers the task.
- Open detail or `result-*.md` records only when a route names the relevant
  subject.
- Return here instead of scanning sibling directories when the route turns out
  to be proposal or reference work.

## Directory Map

- `specification/`: current implemented language behavior, kept as the latest
  specification only.
- `reference/`: durable policy, rationale, and source support.
- `proposals/`: planned or accepted targets not fully implemented. Proposal
  pages in this directory declare `role: proposal`.

## Skip Unless Needed

- Use the directory README files for status and placement routes instead of
  repeating those rules here.
