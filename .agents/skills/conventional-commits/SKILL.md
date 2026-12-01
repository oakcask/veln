---
name: conventional-commits
description: Author or revise git commit messages and pull request titles using Conventional Commits.
---

# Conventional Commits

Write commit messages and PR titles in English using Conventional Commits.
Choose the type and optional component scope from the actual changes.

Repository-specific choices:

- Use `chore(ci)` for CI-only workflow, pipeline, reporting, and automation
  changes. Reserve `feat` and `fix` for product behavior.
- Use `chore` for agent instructions and skills.
- Use `docs` without a scope.
- Use a component or package as the scope; omit it when none fits. Do not use
  phases, milestones, ticket identifiers, or branch names as scopes.
- Mark incompatible public behavior with `!` and explain it in a
  `BREAKING CHANGE:` footer. For PRs, put that explanation under Consequences.

Conftest in `conftest/conventional-commits/` checks subject syntax,
scoped `docs` subjects, and product types with CI scopes. It does not determine
whether the type accurately describes the diff; review that choice.
