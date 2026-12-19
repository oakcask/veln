---
role: specification
authority: normative
update-when: The veln run command selection, analysis or execution gate, entry argument, runtime diagnostic, stdout, or JSON behavior changes.
specification-coverage: usage=#run-command; behavior=#analysis-and-execution-gates; limits=#limits
---

# Run Command

Use `veln run [--json] ENTRY [INPUTS ...] [-- ENTRY_ARGS ...]` to execute one
discovered entry. `ENTRY` is the required function name; `INPUTS` are source
files or directories in the [selected package](command-analysis.md#shared-command-analysis).
The initial source selection excludes `.test.veln` companions. If no sources
remain, analysis falls back to package-wide discovery. For example, passing
an empty directory can select an entry defined elsewhere in the package.
Fallback does not skip companion target validation: a discovered companion
without a matching source still reports `module.companion_missing_target`.
Explicitly passing a companion file instead reports `module.test_only_run_input`
before source analysis.
`--json` captures the result in the [run JSON](run-json.md) envelope;
without it, human diagnostics and process streams are used.

## Entry and arguments

The entry must be a discovered function. Arguments after `--` are entry
arguments, not source paths. Parameters may be `String`, `Int`, `Float`,
or `Bool`. Strings pass through unchanged; integers parse as decimal signed
integers; booleans must be exactly `true` or `false`. For `Float`, the CLI
first validates the argument using Rust's `f64` parser. After launch, the
JVM entry converts the original text with `Double.parseDouble`.

A final variadic parameter may use those element types and gathers additional
arguments into `List<T>`. Non-variadic entries require exact arity;
variadic entries require at least their fixed parameter count. After the
pre-entry [analysis gates](#analysis-and-execution-gates) pass, an unresolved
entry name or invalid argument count, type, or conversion makes `run` exit
with status 1 before reachable lowering or user code. These entry and argument
errors write a human diagnostic to stderr and emit no JSON, even with `--json`.
An earlier analysis error prevents entry validation and can emit the
[shared diagnostic envelope](run-json.md#static-diagnostic-gate) instead.

## Analysis and execution gates

Parse errors and invalid source-path module identities in the selected
analysis block `run` before entry lookup, even in a selected file that the
entry does not use. For example, selecting `App.veln` reports invalid module
casing; a file outside the selected analysis does not contribute that error.
A module header in a regular source file reports `module.source_mod`. An
invalidly cased name in that header also reports `name.invalid_case`.
Entry resolution, argument conversion, selected semantic diagnostics,
reachable holes, checked-core readiness, and typed-IR readiness also gate
backend launch. Reachability follows qualified calls through selected-file
imports. An explicit alias qualifier and the import's full written path
select the same target identity for reachability;
the [name-resolution specification](name-resolution.md#explicit-import-aliases)
defines their lookup boundary, including the importing package and module that
own each binding. Imports in same-spelled modules from different packages do
not cross-quarantine during reachable lowering. A reachable invalid dependency
declaration blocks the run; unreachable declarations in an imported dependency
do not block the entry through reachable lowering. An unimported manifest
dependency is not analyzed. A semantic error confined to an unreachable local
function does not block the entry through reachable lowering. Alias-qualified,
full-written-path, and bare calls retain the selected module identity through
JVM execution when distinct imported modules export the same function name.
The selected entry also retains its declaring-module identity when a reachable
imported module exports a function with the same name; the imported function
cannot replace the JVM launch target. The
[runnable-entry effect gate](effects.md#effect-labels) likewise uses the
selected entry's retained effects rather than an imported declaration's effects;
a retained user-defined effect blocks execution before JVM launch.

Named-generic and function variance failures are an exception to the local
reachability boundary. A `type.mismatch` whose nested incompatibility path
contains a named argument, function input, variadic element, function result,
or effect set blocks the complete checked program. `run` reports every such mismatch
from the selected whole-project analysis before entry selection and does not
generate an artifact or launch Java, even when the rejected declaration is
unreachable from the entry.

A [constant zero `Int` divisor](types.md#constant-integer-divisor-admission)
blocks `run` when its enclosing declaration is reachable from the entry.
A branch that will not execute within a reachable function is still checked.
A divisor error in an unreachable function does not block the selected entry.
In JSON mode a blocking divisor error uses the
[static diagnostic envelope](run-json.md#static-diagnostic-gate).
Ordinary `run` does not generate or analyze sources from documentation
examples. Use [`veln test`](command-test.md#executable-doctests) to check them.

A module immutable value declaration in the selected analysis is semantically
checked before backend launch, even if no reachable function references it.
Invalid finite-data initializers, annotation mismatches, public visibility
failures, imported lookup failures, and dependency cycles across package
sources report their semantic diagnostics. An unsupported initializer does
not use executable divisor admission. It retains the
[initializer's type checks](types.md#module-immutable-value-initializers),
including the zero-divisor diagnostic for a literal integer zero in `%`. An
unused declaration with an invalid initializer still uses the
[static diagnostic envelope](run-json.md#static-diagnostic-gate) in JSON mode.
Imported lookup retains package-aware declaration identity. A valid initializer
supplies immutable finite data to the selected program without running user
code during initialization.

Variant-refinement errors inside that existing analysis boundary block backend
launch, including errors for which recovery retains a type or constructor
identity. Human and JSON output render the same underlying diagnostic using
[their respective fields and locations](run-json.md#static-diagnostic-gate).
Entry resolution and argument validation gate reachable lowering, so an
invalid invocation reports its entry or argument failure before a reachable
refinement error.

A reachable `begin` expression or `defer` statement proceeds through
checked-core and typed-IR readiness and executes through the JVM backend. Its
cleanup ordering, failure precedence, and cancellation behavior are specified
by the [execution boundary](execution.md#runtime-readiness-and-host-boundaries).

A selected entry cannot require call-site context because no Veln call
expression invokes it. Direct calls within the reachable program do supply
call-site context, including forwarding through call-site-aware wrappers.
Runtime contracts in those functions can read the supplied built-in value.
Their direct calls to other call-site-aware functions forward that value.
Indirect calls through function values supply call-site context when the
runtime value is call-site-aware. Calling a call-site-aware function from a
runtime contract on an ordinary function blocks execution before backend
launch. This boundary is deliberate: an ordinary function's contract does not
construct hidden call-site context. The exact propagation and remaining
limits are specified by
[Call-site Declarations](call-site-declarations.md).

The reachable program is lowered to typed IR and Java 25 classfiles. Ordinary
execution does not write Java source or invoke a Java source compiler. After
resolving the cache root and before creating its directory or loading classes,
`run` invokes the selected `java -version` and requires major version 25 or
newer. An older runtime produces an owned tool error that names required major
25 and the detected major; it does not launch `VelnEntry`. Missing Java or an
unsuccessful, malformed, or conflicting version response is a JDK setup
failure. The probe accepts the major only from a `java version "VERSION"` or
`openjdk version "VERSION"` banner, so unrelated wrapper output cannot satisfy
the requirement. There is no older-runtime fallback.

JVM classfile generation can reject a program that exceeds a classfile
representation limit. This failure occurs after typed-IR readiness and before
cache configuration, artifact publication, or Java launch. The command writes
`veln: JVM backend could not generate the program: REASON` to standard error
and exits with status 2. This is a command error, so `--json` does not emit a
run JSON envelope for it.
An accepted module immutable string or finite initializer is not rejected only
because its complete representation exceeds one constant-pool string or one
method, or because its construction constants exceed one generated class
constant pool. The backend emits bounded pieces and preserves the complete
value even when several initializers share declaration storage; the
[execution boundary](execution.md#runtime-readiness-and-host-boundaries)
defines the supported values and remaining classfile limits.

## JVM cache

Generated classfiles are cached by backend content below the selected user
cache root. The default is selected by operating system:

| System | Default base and root |
| --- | --- |
| Unix other than macOS | `XDG_CACHE_HOME/veln` when `XDG_CACHE_HOME` is absolute and non-empty; otherwise `HOME/.cache/veln` under an absolute, non-empty `HOME`. |
| macOS | `HOME/Library/Caches/veln` under an absolute, non-empty `HOME`. |
| Windows | `LOCALAPPDATA/veln` under an absolute, non-empty `LOCALAPPDATA`. |

`VELN_CACHE_DIR`, when set, must be non-empty and lexically absolute and names
the complete cache root without an added `veln` component. Native strings are
retained without canonicalization.

After source analysis, entry selection, and JVM generation, `run` performs the
launch boundary in this order:

1. discover an executable Java launcher;
2. resolve the cache root lexically;
3. probe the selected launcher and require Java major 25 or newer;
4. create the cache directory;
5. reuse or prepare and publish the generated classes;
6. launch `VelnEntry`.

An invalid relative `VELN_CACHE_DIR` therefore fails before a discovered Java
24 launcher is probed. With a valid cache root, the same launcher produces the
owned required-major and detected-major error before the directory is created.
Empty or relative overrides do not fall back to a host base; unavailable or
unusable roots do not fall back to the package, working directory, `target`,
or a temporary directory. Commands that do not reach JVM execution do not
inspect cache configuration.

A cache miss publishes emitted classfiles. A hit validates its manifest and
classfiles before Java launch. Invalid entries are removed and replaced before
execution. If removal fails, the existing invalid entry remains and the
command reports a cache error before Java launch; it does not execute or select
a fallback root. If removal succeeds but preparation, validation, or
publication fails, no partial replacement is published. Concurrent writers
use only complete entries matching their generated program; a losing writer
revalidates the published winner and does not delete it. Abandoned cache
coordination produces a bounded pre-launch error; remnants are never executed.
See the [run JSON envelope](run-json.md#envelope) for the distinction between
cache-root errors and a missing entry class after class preparation.

## Human output and errors

Human mode forwards process stdout and stderr and returns the Java status for
ordinary runtime failures. Contract failures identify the failed clause at its
source span and place blame and related facts in diagnostic details. Decode,
schema, byte-write, and protocol failures use the diagnostic shapes routed by
[run JSON](run-json.md). For a structured runtime failure, human output prints
attached cleanup failures after the primary message in cleanup execution
order. If the primary failure is reported only as a JVM stack trace, the
attached failures appear as `Suppressed:` entries in stderr instead. See the
[structured projection](run-json.md#envelope) for which failures appear in
`error.related`. Runtime trace files remain isolated to this invocation.

An excluded constructor returned by explicit schema runtime validation reports
`schema.variant_refinement_mismatch` at the exact supplied byte offset. A
negative supplied offset reports `schema.validation_offset_invalid` before
field traversal. Human mode identifies the failed fact and renders the terminal
schema followed by every containing composed-schema or anonymous-record field,
source-ADT constructor and named or zero-based positional payload, decimal list
or vector index, and dictionary key before the rejected field. It renders
decoded dictionary-key text and the mismatch or offset reason as related
context. Direct and mutual recursive source-ADT values retain the constructor
and payload segments for every visited value occurrence, including repeated
uses of the same validation shape.

Integer division by zero during schema predicate evaluation stays inside the
schema-validation result boundary. Explicit validation reports
`schema.validation_failed` with the supplied offset and field or schema path;
a generated binary decoder returns its schema predicate division failure as an
ordinary entry `Err`. Neither path exposes a JVM arithmetic exception. The
predicate and decoder boundaries are specified by the
[execution specification](execution.md#runtime-readiness-and-host-boundaries),
and `--json` projection is specified by [run JSON](run-json.md).

If `net::system()` returns a host socket failure from `listen` or `connect` and
the selected entry returns that `Err`, human mode prints the stable transport
failure message instead of the rendered `NetError` value. The primary message
retains the failed operation and transport category. Related notes report the
known local or peer endpoint, the lifecycle phase, false input, output, and
ownership commit facts, and the platform cause. A plain `Err` without carried
diagnostic provenance keeps the ordinary rendered-result behavior.

A remainder divisor discovered to be zero at runtime fails with
`runtime.remainder_by_zero` and the message `remainder divisor is zero` at the
divisor location. A related note identifies the complete remainder operation.
Output produced before the failure is retained, and later statements do not
execute. [Run JSON](run-json.md) specifies the JSON projection. When the
operation occurs in a runtime contract predicate, this runtime failure is
reported instead of a contract-violation diagnostic.

If an ordinary `Int` division evaluates its divisor to zero at runtime,
it fails with a JVM arithmetic exception. Unlike remainder, it does not report
a Veln diagnostic identifier, divisor location, or related operation note.
A dynamic shift count outside `0..63` fails with a JVM message that names the
count and operator. Human mode forwards the message without a diagnostic ID
or source location. If folding reduces the count to an out-of-range constant,
the located `runtime.invalid_shift_count` diagnostic identifies the original
count expression and includes the complete shift as related context.
Division and shift failures unwind registered cleanup and stop later statements
in the failing task. Earlier output is retained. If the failure reaches the entry, the command fails and the
[run JSON contract](run-json.md#runtime-failures) defines its report shape.
If a spawned task instead fails with the JVM division exception,
[`task::join`](effects.md#concurrency-calls) returns `Err(JoinError)`
and the caller can continue.

## Limits

The command does not execute unreachable code, acquire dependencies, or fall
back to another cache root after a configuration failure. Static gates prevent
artifact generation and Java launch, so no user output is produced before a
static failure. Backend representation failures also prevent artifact
publication and Java launch. Java versions older than 25 prevent cache-directory
creation and entry launch. A call-site-aware entry is a static failure
even when its body does not read the built-in value.

## References

Implementation: `crates/veln-cli/src/commands/run.rs`. JVM report projection:
`crates/veln-cli/src/commands/run_report.rs`. Machine fields and runtime
projections: [run-json.md](run-json.md). The
`examples/specification/run/companion-production-exclusion/` case checks
companion exclusion when no path is passed and the package contains a
production entry. The
`examples/specification/run/companion-explicit-run-rejection-json/` case
checks rejection of an explicitly named companion file. The
`examples/specification/run/identifier-casing-module-header-json/` case
checks rejection before launch. The
`examples/specification/run/integer-unreachable-divisor-json/` case checks
that the entry runs and the report omits unreachable divisor errors.
The cases in
`examples/specification/run/integer-bitwise-invalid-dynamic-shift-human/` and
`examples/specification/run/integer-bitwise-invalid-dynamic-shift-json/`
check the forwarded message and the JSON fallback, respectively.
The
[`schema-runtime-recursive-source-adt-validation`](../../examples/specification/run/schema-runtime-recursive-source-adt-validation/)
case checks a deep recursive mismatch path through the JSON command boundary.
The
[`generic-function-variance-command-rejected-json`](../../examples/specification/run/generic-function-variance-command-rejected-json/)
case checks that all whole-project variance blockers stop artifact generation,
Java launch, and user output before reachability can exclude the declaration.
The command-boundary examples cover
reachable acceptance under
`examples/specification/run/adt-variant-refinement-command-reachability/`
and recovered annotations under the adjacent
`adt-variant-refinement-command-recovery-human/` and
`adt-variant-refinement-command-recovery/` cases. The
[`explicit-import-alias-entry-target`](../../examples/specification/run/explicit-import-alias-entry-target/)
case checks selected-entry identity when an imported function has the same
name. The
[`java-25-execution-baseline`](../../examples/specification/run/java-25-execution-baseline/)
case checks successful Java 25-or-newer class loading and entry launch. The
[`explicit-import-alias-owner-package-scope`](../../examples/specification/run/explicit-import-alias-owner-package-scope/)
case checks that application and standard-library import owners with the same
module spelling remain independently executable.
