---
name: ci-message-policy
description: Write or review CI-visible messages that must tell maintainers what happened and what to do next.
---

# CI Message Policy

A CI-visible message must identify the failed fact or required action. Make
both the next useful action and why it protects the project clear, either in
the message or nearby evidence such as the job name, artifact, or linked policy.

Keep provenance and implementation detail in logs or details. Link the
smallest useful evidence. A bare "script failed", "threshold exceeded", or
"see logs" is insufficient when a concrete repair action is known.

Check rendered annotations, generated comments, multiline output, and
truncation when the change affects them. Prefer tests of meaningful reported
conditions and usable evidence over assertions that freeze incidental wording.
