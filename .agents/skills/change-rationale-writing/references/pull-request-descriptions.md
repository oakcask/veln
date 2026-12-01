# Pull Request Descriptions

Use the four sections in `.github/pull_request_template.md`; that template
owns their names, order, and purpose. The description checker enforces the
section structure and the breaking-change line, not the quality of reasoning.

In Compliance and Revisit Triggers, identify how future changes preserve a
material decision and what observable change would invalidate its premise.
Name the relevant assertion, regression scenario, invariant, or review rule
and explain which decision boundary it protects. An unchanged test is useful
only when its relevant assertion is identified.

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
