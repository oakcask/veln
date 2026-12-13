---
name: proposal-implementation-audit
description: Select, implement, review, or close proposal work while keeping current specifications and proposal state aligned.
---

# Proposal Implementation Audit

## Goal

Prevent implemented behavior from remaining documented only as proposal text.
When proposal work lands, the current specification and executable examples
must become the source of truth, and proposal records must no longer describe
completed behavior as future work.
The current specification is the authoritative explanation of implemented
behavior. Executable examples, checked fixtures, and grammar corroborate that
explanation. Apply the writing policy in
`docs/reference/documentation-authoring.md`; readers must understand usage,
behavior, and limits without reconstructing them from tests.

## Workflow

1. When selecting work, choose only from the Ready section of
   `docs/proposals/README.md`. If it has no ready target, report that there is no
   target rather than selecting from another section.
2. Identify the proposal page or proposal section that the code change
   implements.
3. Treat proposal indexes, routing pages, and broad follow-up inventories as
   navigation, not implementation targets. Stop when the target is implemented,
   closed, superseded, rejected, or already covered by `docs/specification/`.
4. Compare the implemented behavior with the matching focused page under
   `docs/specification/`, starting from `docs/specification/topic-map.md` when
   the target page is unclear.
5. Keep the comparison scoped to the chosen proposal page. Do not use nearby
   design-wall, broad follow-up, or implemented-history text as requirements
   unless the selected proposal page points to it.
6. Add or update executable specification evidence first when the
   behavior can be checked mechanically. Use `examples/specification/` for
   observable source, diagnostics, command output, JSON, formatting, generated
   docs, runtime output, tests, or repair output. Use
   `docs/specification/source-surface-executable.pl` or nearby checked
   fixtures for source-surface grammar behavior.
7. Update the smallest matching `docs/specification/` prose page only after the
   executable evidence is in place or after deciding that no practical
   executable evidence exists. Explain usage, observable behavior, and limits; cite evidence as support,
   without reproducing a test-case inventory.
8. Audit `docs/proposals/README.md` and the implemented proposal page:
   completed behavior must not remain cataloged as planned or future work.
9. For fully completed proposals, remove the proposal page and its catalog
   entry after the current specification and executable evidence cover the
   implemented behavior.
10. For rejected, superseded, or otherwise closed proposals, remove the page
    from `docs/proposals/` and its catalog. Preserve only durable rationale that
    remains useful independently of the proposal lifecycle, and place it in
    the matching `docs/reference/source-decisions/` area.
11. For partially completed proposals, keep only the unimplemented remainder in
    `docs/proposals/`; rewrite the page and catalog entry so they clearly name
    the remaining planned work.
12. Before finishing, search for stale proposal-only wording around the changed
    feature and make sure current-behavior claims point to `docs/specification/`
    or checked examples instead of proposal text.

For typing, inference or admission changes use `$typing-executable-specification`.
Check the proposal's completion conditions for rule and fixture changes.
Compare the projected rule diff with the new and rejected cases. Flag missing
evidence or an unjustified unchanged model before closing the proposal.

## Specification Update Routes

When the matching current-behavior page is unclear, read
[specification-routes.md](references/specification-routes.md). Do not read it
when the selected proposal already points to the relevant specification and
executable evidence.

## Review Checklist

When authoring or reviewing readiness gates, apply
[Readiness and Completion](../../../docs/reference/proposal-authoring.md#readiness-and-completion).
Check whether each pre-Ready evidence requirement resolves a named design
choice; move implementation acceptance to completion conditions. Route needed
code or measurement to the policy's independently selectable investigation
work rather than treating a Design In Progress parent as an implementation
target.

- The behavior implemented by code is present in executable specification
  evidence when practical, such as `examples/specification/`,
  `docs/specification/source-surface-executable.pl`, checked fixtures,
  compiler tests, or CLI harness cases.
- Current specification pages explain usage, behavior, and limits, with
  checked evidence supporting mechanically verifiable claims.
- `docs/proposals/README.md` no longer lists completed work as planned.
- Completed proposal pages and bounded review-result snapshots are absent from
  `docs/`; current specification and executable evidence own implemented
  behavior.
- Rejected, superseded, and otherwise closed proposal pages do not remain under
  `docs/proposals/`.
- Any proposal text left behind describes only unimplemented follow-up work.
- The final response names the specification and example updates, or explicitly
  states why none were needed.

## Placement Rules

- Do not cite `docs/proposals/` as current behavior after implementation.
- Do not move text from a proposal into `docs/specification/` until current
  code and tests support it.
- Do not move rationale-only material into `docs/specification/`; keep durable
  rationale in `docs/reference/source-decisions/` and link only when the
  specification needs a route to context.
- Do not preserve obsolete future-tense proposal wording for behavior that is
  now implemented.
- Do not replace behavior explanations with fixture inventories or expand
  prose into a case-by-case transcription of tests.
