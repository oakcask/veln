---
role: proposal
update-when: The selected topic, typing projection contract or catalog generation gates change.
---

# Publish the typing rule view

## Ready scope

The [catalog](../specification/language-reference-catalog.md) should expose the
[typing model](../specification/typing/README.md) without requiring users to run
Prolog. Append the complete `--rules` Markdown to the existing types topic body
so clients need neither a new topic identifier nor a new parser. Bump the
generator contract, not the schema. Distinguish bounded checks from equivalence
and unsupported constructs from rejections. No change to typing behavior.

## Completion

Fail generation on a failed or empty projection. Track its source inputs in
Cargo and catalog CI. Compare the embedded body with fresh SWI-Prolog output
byte for byte, including the final newline, and verify rendering and both
digests. Keep the runtime independent of Prolog and repository files.
