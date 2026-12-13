---
name: typing-executable-specification
description: Design, change, or review Veln typing, inference, and admission behavior against the independent executable typing specification.
---

# Typing changes

## Decide what should change

1. Start at [Types](../../../docs/specification/types.md) and, for rows,
   [Effects](../../../docs/specification/effects.md). Follow the relevant rule
   links into the [model](../../../docs/specification/typing/README.md).
   For planned changes apply the [proposal policy](../../../docs/reference/proposal-authoring.md#readiness-and-completion).
   Describe the changed judgement on resolved inputs before reading compiler
   code. Include a near miss, not just a successful program.
2. In `docs/specification/typing/`, update `type-terms.pl` for the modeled
   domain and `type-relations.pl` for the rules. Use stable
   `rule(Id,Conclusion,Premises)` data, not procedural Prolog. Renaming an ID
   removes a rule and adds another: inspect the generated diff and update
   prose links. Keep validation, failure and orchestration outside the rules.
3. Add ground cases to `typing-fixtures/<family>/accepted/` and `rejected/`.
   Use `unmodeled/` for a deliberate exclusion, never a failed proof in the
   modeled domain. For local facts test a corrupted observation in
   `typing-facts-tests.pl`; change the wire version if the shape changes.
   Retain ordinary compiler regressions and stdlib companions at their own
   boundaries. A compiler correction to an already correct rule needs a
   distinguishing fixture, not a gratuitous rule change.

## Check the evidence

From the repository root, use `$agent-safe-local-runs`. Save the `--rules`
output before and after the change and compare premises as well as IDs.

```sh
swipl -q -s docs/specification/typing/typing-executable.pl -- --rules
bash scripts/agent-run node workflow-scripts/check-typing-executable.mjs
bash scripts/agent-run cargo run --locked -p veln-repo-typing-oracle
bash scripts/agent-run swipl -q --on-error=halt -f none -l docs/specification/typing/generated-programs.pl -g 'generate(2,73)' -t halt
bash scripts/agent-run swipl -q --on-error=halt -f none -s docs/specification/typing/typing-facts-tests.pl -g run_tests -t halt
bash scripts/agent-run bash -o pipefail -c 'target/debug/veln-repo-typing-oracle --corpus | swipl -q --on-error=halt -f none -s docs/specification/typing/typing-executable.pl -t halt -- --coverage'
```

Compare the rule and expression counts separately, including both denominators,
unexercised IDs and unsupported nodes. Review the changed judgement even if
both percentages rise. An unmodeled node or a passing corpus is not evidence
that a new behavior is covered.

## Resolve disagreements

Check the smallest conflicting input against the prose. Correct a mistaken
rule separately from a compiler bug. For the latter open a regression-tested
`fix(sema)` PR. If ambiguous, document the alternatives and seek a specification
clarification. For an unresolved comparison only, follow the
[ledger contract](../../../docs/specification/typing/README.md#assignment-rules)
in `known-divergences.pl` with an existing corrective PR URL. Remove resolved
entries. Never suppress a certificate failure by counting it as success.

In review, request missing rule, fixture or comparison evidence before signing
off. If the model does not change, verify the stated reason against the actual
scope and name the remaining blind spot in the PR.

## Maintain the mechanized core

When a change touches a [proved judgement](../../../docs/specification/typing/README.md#mechanized-core),
review the corresponding Lean definition and theorem hypotheses against the
new premises. Update the executable comparison and both enumerations together
if its domain changes. Run the linked pipelines with the `lean-toolchain` pin;
review missing, duplicate and unequal results rather than importing compiler
ledger exceptions. Do not assume a goal, suppress a proof warning or replace a
universal proof with a sample. Review toolchain upgrades with `$dependency-review`
and update the proof workflow version and official archive digest together.
