# Pull Request Descriptions

Use the four sections in `.github/pull_request_template.md`; that template
owns their names, order, and purpose. The description checker enforces the
section structure and the breaking-change line, not the quality of reasoning.

In Compliance and Revisit Triggers, identify how future changes preserve a
material decision and what observable change would invalidate its premise.
Name the relevant assertion, regression scenario, invariant, or review rule
and explain which decision boundary it protects. An unchanged test is useful
only when its relevant assertion is identified.

Corrections to existing behavior must be separate, regression-tested `fix:`
pull requests, not part of a `feat:` or refactoring pull request. This also
applies to bugs found while developing a feature or refactoring.

For a `fix:` pull request, Compliance and Revisit Triggers must identify the
broken invariant and the type boundary, verifier check, or regression assertion
that now protects it. Explain what violation that mechanism detects. If a type
or verifier cannot enforce the invariant, explain why, name the test or review
rule used instead, and state the remaining risk.

Reviewers enforce the separation of corrections from other work and the link
between each invariant and its protection. The description checker validates
structure, not whether a feature conceals a correction or an assertion protects
the claimed invariant. A hidden correction or a `fix:` PR without the required
invariant and protection rationale is a review failure. Review can miss hidden
corrections; reconsider automation if a reliable semantic signal becomes
available, rather than adding a keyword check.

Use review-only enforcement when automation would be disproportionate. State
the observable noncompliance condition and residual risk. Do not invent a
trigger to fill the section or use calendar reminders in place of observable
conditions.

Do not list commands or current outcomes that CI can report, including passing
tests, formatting, linting, compilation, or generated-file checks.

For a breaking change, mark the title with `!` and include a
`BREAKING CHANGE: ...` line under Consequences that explains the incompatible
contract from the consumer's perspective.

When a PR records a durable decision, include meaningful alternatives,
consequences, remaining risk, and the conditions for reconsideration. Keep the
detail proportional to the decision; ordinary implementation details do not
need a separate decision record.
