---
role: specification
authority: normative
update-when: The veln explain command listing, diagnostic lookup, or output behavior changes.
specification-coverage: usage=#explain-command; behavior=#explain-command; limits=#explain-command
---

# Explain Command

Use `veln explain <DIAGNOSTIC_ID>` to print a diagnostic title, meaning, and
repair-oriented note. Use `veln explain --list` to print one `ID - title`
line per entry in the explanation catalog. This is not a list of every
diagnostic the compiler can emit. The command is read-only: it does not
discover, parse, check, lower, compile, or run source.

If `--list` and a diagnostic ID are both supplied, the command prints the
catalog. Without `--list`, a missing or unknown ID is a command-line error.
Extra positional arguments are rejected. The catalog includes hole,
contract-predicate, and satisfy-parser diagnostics such as
`hole.unfilled`, `hole.satisfy_type_mismatch`, `parse.contract_predicate`,
and `parse.satisfy_predicate`; `--list` is authoritative when the catalog
changes. For example, `type.division_by_zero` and `type.remainder_by_zero`
are [check diagnostics](diagnostics-json.md#diagnostic-families), not
explanation entries.

## References

The command is implemented in `crates/veln-cli/src/commands/explain.rs`.
CLI validation tests cover list, lookup, missing-topic, unknown-topic, and
extra-topic failures.
