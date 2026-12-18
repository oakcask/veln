---
role: specification
authority: normative
update-when: The veln explain command listing, diagnostic lookup, or output behavior changes.
specification-coverage: usage=#explain-command; behavior=#explain-command; limits=#explain-command
---

# Explain Command

Use `veln explain <DIAGNOSTIC_ID>` to print a diagnostic title, meaning, and
repair-oriented note. Use `veln explain --list` to print one `ID - title` line
per diagnostic with a built-in explanation. The help label “List known
diagnostics” refers to this explanation list, not to every diagnostic the
checker can emit. For example, the checker can emit `type.division_by_zero`
without a corresponding `explain` entry. The command is read-only: it does
not discover, parse, check, lower, compile, or run source.

Supply `--list` or one diagnostic ID. If both are supplied, `--list` takes
precedence. More than one ID is a command-line error. Without `--list`, a
missing ID or an ID with no built-in explanation is also an error. The catalog
includes hole, contract-predicate, and satisfy-parser diagnostics such as
`hole.unfilled`, `hole.satisfy_type_mismatch`, `parse.contract_predicate`,
and `parse.satisfy_predicate`; `--list` is authoritative when the catalog
changes.

## References

The command is implemented in `crates/veln-cli/src/commands/explain.rs`.
CLI validation tests cover list, lookup, missing-topic, unknown-topic, and
extra-topic failures.
