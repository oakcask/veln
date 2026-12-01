---
name: symbol-rename-audit
description: Audit a symbol, field, output key, metric, or diagnostic rename or removal across repository surfaces.
---

# Symbol Rename Audit

For public APIs, serialized fields, CLI output, diagnostics, or generated
interfaces, identify the old and new names and affected consumers. Backward
compatibility is not required by this project; retain an alias only when the
chosen contract calls for it.

Search exact names and relevant spelling or family variants before and after
the change. Inspect implementation, consumers, tests, schemas, generated
artifacts, and current documentation. Review remaining old-name hits for
intentional aliases, absence assertions, external identifiers, or missed work.
A successful build alone does not cover these surfaces.

Use the relevant contract tests to check the new observable shape and, when
material, removal of the old shape. Do not add negative assertions for every
private symbol or introduce a permanent ban on an old internal name.

For an ordinary private rename, use scoped searches and compiler checks;
a migration inventory and per-hit completion report are unnecessary.

Report material residual old names or follow-up work. For a public breaking
change, explain the removed and replacement contracts under Consequences in
the PR template, using the `!` title marker and `BREAKING CHANGE:` line.
