---
name: change-rationale-writing
description: Write commit bodies, pull request descriptions, release notes, or change decision records that explain rationale and consequences.
---

# Change Rationale Writing

Write published change descriptions in English. Explain the problem, resulting
behavior, reason for the approach, and material consequences. Include tradeoffs
and residual risks when relevant; do not invent rationale or evidence.

For a commit body, add only the context the subject cannot convey. For release
notes, lead with user-visible behavior and compatibility.

For typing, inference or admission changes, identify changed executable rule
IDs, distinguishing fixtures and comparison coverage in the PR, or explain
why the model stays unchanged and what else checks the change.

For a PR description or a decision recorded in one, use
[the repository PR template](../../../.github/pull_request_template.md).
Read [pull-request-descriptions.md](references/pull-request-descriptions.md)
for the project-specific decision and evidence policy.
