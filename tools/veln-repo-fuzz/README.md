# Compiler fuzz smoke

This repository-maintenance binary mutates a small source corpus. It exercises
real parsing and semantic publication without invoking the backend, Java, or
host effects. It is **not coverage-guided fuzzing** and does not replace longer
campaigns or the metamorphic tests in `crates/veln-sema/src/tests/`.

Run a bounded campaign from the repository root:

```sh
CARGO_BUILD_JOBS=2 bash scripts/agent-run cargo build --locked -p veln-repo-fuzz
bash scripts/agent-run target/debug/veln-repo-fuzz smoke parser 10000 17 .cache/fuzz/parser
bash scripts/agent-run target/debug/veln-repo-fuzz smoke sema 10000 17 .cache/fuzz/sema
```

The arguments after the target are the campaign duration in milliseconds
(1..60000), a nonzero deterministic seed, and a reproducer directory. The
parent runs one isolated worker at a time. It stops dispatching at the campaign
deadline. An active case can take at most two additional seconds before the
parent kills and reaps it. Use the guarded runner for an inherited memory
limit and a whole-campaign timeout; this binary does not install a memory
limit itself. The compiler workers do not spawn descendants.

The parser target decodes mutated bytes as lossy UTF-8 and calls the source
parser. The sema target parses, lowers the surface AST, and calls checked
semantic publication. Accepted IR passes the production WS3 verifier with
its declaration-derived symbol environment. The target does not invent
external declarations from the references under test or use the closed-program
verifier on partially linked standard-library references. Parse and semantic
diagnostics are normal outcomes. Panics, aborts, nonzero worker exits, and
per-input timeouts fail the campaign.

Failures preserve exact input bytes (`.input`), seed/iteration/failure reason
(`.txt`), and worker diagnostics (`.stderr`). Existing reproducers are never
overwritten. Replay a saved input with the same compiler revision:

```sh
bash scripts/agent-run target/debug/veln-repo-fuzz worker sema < .cache/fuzz/sema/REPRODUCER.input
```

## Scope and exclusions

The initial corpus covers generic calls, public/local alias chains, structural
records, rejection recovery, and Unicode. Seed execution precedes mutations.
Insertions, deletions, replacements, and corpus splicing produce both valid
and invalid source. The seed makes the mutation sequence reproducible; the
wall-clock budget determines how much of that sequence is executed. Unit tests
require accepted semantic seeds so a diagnostic-only campaign cannot pass as
coverage of typed IR.

Inputs above 4096 bytes or 48 structural openers are excluded **before** worker
execution and counted in the summary. The conservative opener count includes
punctuation `(`, `[`, `{`, `<` and block keywords, including occurrences in
strings/comments. It is not a Veln syntax-depth definition. This exclusion
keeps the initial smoke away from the compiler's known deep-input recursive
stack exhaustion; it also excludes some shallow, wide inputs. It is neither a
proof of stack safety below the bound nor a compiler limit. In-scope failures
are never silently classified as that known exclusion. Decide compiler depth
handling separately, with a regression-tested `fix:` PR, rather than changing
language behavior in this test mechanism.

The regular Rust suite includes a short isolated smoke for both targets.
Longer campaigns are opt-in local runs; no optional GitHub Actions workflow is
installed. Revisit coverage-guided tooling and campaign scope when this small
mutation corpus stops finding useful combinations or a dedicated fuzz runner
with explicit resource budgets is available.
