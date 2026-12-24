---
role: specification
authority: normative
update-when: The veln run command selection, analysis or execution gate, entry argument, runtime diagnostic, stdout, JSON behavior, or checked human run diagnostic evidence changes.
specification-coverage: usage=#run-command; behavior=#analysis-and-execution-gates; limits=#limits
---

# Run Command

Use `veln run [--json] ENTRY [INPUTS ...] [-- ENTRY_ARGS ...]` to execute one
discovered entry. `ENTRY` is the required function name; `INPUTS` are source
files or directories. `--json` captures the result in the [run JSON](run-json.md) envelope;
without it, human diagnostics and process streams are used.

## Entry and arguments

The entry must be a discovered function. Arguments after `--` are entry
arguments, not source paths. Parameters may be `String`, `Int`, `Float`,
or `Bool`. Strings pass through unchanged; integers parse as decimal signed
integers; floats parse as JVM double-precision decimal text; booleans must be
exactly `true` or `false`.

A final variadic parameter may use those element types and gathers additional
arguments into `List<T>`. Non-variadic entries require exact arity;
variadic entries require at least their fixed parameter count. An arity,
unsupported parameter type, or conversion failure blocks execution before
reachable lowering and user code. These failures use the human stderr form
even when `--json` is present; they do not produce a run JSON envelope.

## Analysis and execution gates

Parse, selected source-path module identity, entry resolution, argument
conversion, selected semantic diagnostics, reachable holes, checked-core
readiness, and typed-IR readiness all gate backend launch. Source errors in
loaded code, including parse errors, and invalid module-header casing block
entry selection even when the selected entry would not reach that code.
Reachability for the remaining semantic diagnostics follows qualified calls
through selected-file imports. An explicit alias qualifier and
the import's full written path select the same target identity for reachability;
the [name-resolution specification](name-resolution.md#explicit-import-aliases)
defines their lookup boundary, including the importing package and module that
own each binding. Imports in same-spelled modules from different packages do
not cross-quarantine during reachable lowering. After the whole-project source
and variance gates, a reachable invalid dependency declaration blocks the run.
The remaining semantic diagnostics for unreachable local functions,
unreachable declarations in imported dependencies, or unimported manifest
dependencies do not block the selected entry. Alias-qualified,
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

A module immutable value declaration in the selected analysis is semantically
checked before backend launch. Invalid finite-data initializers, annotation
mismatches, public visibility failures, imported lookup failures, and
dependency cycles across package sources report their semantic diagnostics.
Imported lookup retains package-aware declaration identity. A valid initializer
supplies immutable finite data to the selected program without running user
code during initialization.

Variant-refinement errors inside that existing analysis boundary block backend
launch, including errors for which recovery retains a type or constructor
identity. Human and JSON output derive the diagnostic code, details, primary
span, and related notes from the same diagnostic. Entry resolution and argument
validation gate reachable lowering, so an invalid invocation reports its entry
or argument failure before a reachable refinement error.

An ordinary `Int` division or remainder with a
[constant-zero divisor](types.md#constant-integer-divisors) is also a semantic
error. After validating the entry and its arguments, `run` reports this error
in reachable declarations before Java launch. A branch that would not execute
still counts if its enclosing declaration is reachable. A zero-divisor error
confined to an unreachable function does not by itself block the selected entry.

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
representation limit. If generation returns an error, the command stops after
typed-IR readiness and before cache configuration, artifact publication, or Java
launch. It writes `veln: JVM backend could not generate the program: REASON`
to standard error and exits with status 2. This is a command error, so `--json`
does not emit a run JSON envelope for it.
An accepted module immutable string or finite initializer is not rejected only
because its complete representation exceeds one constant-pool string or one
method, or because its construction constants exceed one generated class
constant pool. The backend emits bounded pieces and preserves the complete
value even when several initializers share declaration storage; the
[JVM classfile limits](execution.md#jvm-classfile-limits)
section defines the supported values and remaining classfile limits.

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
5. launch `VelnEntry`.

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

## Human output and errors

Human mode forwards process stdout and stderr and returns the Java status for
ordinary runtime failures. For a violated contract, the JVM prints the
clause, predicate, function, blame, source path, and node identifier. The
structured clause span is available in
[run JSON](run-json.md#runtime-failures). Decode, schema, byte-write, and
protocol failures use the diagnostic shapes routed by [run JSON](run-json.md).

When the JVM renders a Veln diagnostic, it prints the related cleanup notes on
stderr as `related cleanup failure: MESSAGE` lines after the primary diagnostic
and any location notes. The
[execution cleanup rules](execution.md#runtime-readiness-and-host-boundaries)
select and order those notes, including notes found in a repeated failure's
unwind.
The [HTTP/2 service specification](http2.md#connection-drivers-and-services)
defines which service close failures add related diagnostics when a worker
failure propagates through join.
If the entry returns an `Err(JoinError)` that carries cleanup failures, the CLI
appends those failures to the human result report in the same order. Runtime
trace files remain isolated to this invocation.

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

If an `Int` divisor inside a schema predicate evaluates to zero, the failure
stays inside the [schema result boundary](execution.md#schema-execution).
If the entry returns an error from explicit `validate`, human mode reports
`schema.validation_failed` with the supplied offset and predicate path. If the
entry returns the plain error from a generated binary decoder, human mode
renders that error value.
Neither path exposes a JVM arithmetic exception. Handling the error within the
program does not by itself fail the run. See
[run JSON result projections](run-json.md#returned-result-values) for machine output.

If `net::system()` returns a host socket failure from `listen` or `connect` and
the selected entry returns that `Err`, human mode prints the stable transport
failure message instead of the rendered `NetError` value. The primary message
retains the failed operation and transport category. Related notes report the
known local or peer endpoint, the lifecycle phase, false input, output, and
ownership commit facts, and the platform cause. A plain `Err` without carried
diagnostic provenance keeps the ordinary rendered-result behavior.

A remainder divisor that evaluates to zero at runtime fails with
`runtime.remainder_by_zero` and
the message `remainder divisor is zero` at the divisor location. A related note
identifies the complete remainder operation. Output produced before the
failure is retained, and later statements do not execute. The JSON projection
is specified by [run JSON](run-json.md). When the operation occurs in a
runtime contract predicate, this runtime failure is reported instead of a
contract-violation diagnostic.

If ordinary `Int` division by zero is the uncaught primary failure, `run`
exits with status 1 and writes `runtime.division_by_zero` and the message
`division divisor is zero` to stderr at the divisor expression. A divisor
read from a binding can fail at runtime. A related note identifies the
complete failing division, not another division on the same line. The located
diagnostic replaces the JVM arithmetic stack trace.

If constant folding reduces a shift count outside `0..63`, execution fails
with `runtime.invalid_shift_count` at the original count expression. A
related note identifies the complete shift.

For these division, remainder, and shift failures, output produced before the
failure is retained, registered cleanup runs, and later statements on the
failing path do not execute. [Run JSON](run-json.md#runtime-failures) defines
the structured fields.

If an `Int` division written directly in a
[runtime-required contract predicate](contracts.md#runtime-obligations) has a
zero divisor and the arithmetic failure reaches the entry boundary as the
uncaught primary failure, human mode forwards the JVM arithmetic error instead
of a located division diagnostic or a violated-contract report. Suppressed
cleanup failures appear in the JVM output, not as Veln related notes. If
[`task::join`](effects.md#concurrency-calls) returns `Err(JoinError)` for that
failure and the caller completes normally, the command does not report the
arithmetic failure.

## Limits

The command does not execute unreachable code, acquire dependencies, or fall
back to another cache root after a configuration failure. Static gates prevent
artifact generation and Java launch, so no user output is produced before a
static failure. Errors returned by classfile generation also prevent artifact
publication and Java launch. This gate does not cover JVM verification after
launch. Java versions older than 25 prevent cache-directory
creation and entry launch. A call-site-aware entry is a static failure
even when its body does not read the built-in value.

## References

Implementation: `crates/veln-cli/src/commands/run.rs`. JVM report projection:
`crates/veln-cli/src/commands/run_report.rs`. Machine fields and runtime
projections: [run-json.md](run-json.md). The human case at
`examples/specification/run/integer-division-zero-human/case.toml` passes zero
as the first of two divisor arguments. It checks the diagnostic and operation
note for the first division on the line, and the output before failure and
from cleanup. The human cases at
`examples/specification/run/http2-service-abrupt-close-ordered-human/` and
`examples/specification/run/http2-service-abrupt-close-rethrow-defer-human/` check
which related lines follow the worker diagnostic on stderr, including a new
note from a close child task that rejoins the failed worker. The
[`nested close unwind`](../../examples/specification/run/http2-service-abrupt-close-rethrow-nested-defer-human/)
checks that stderr preserves the primary location and does not repeat the
primary or an existing related message. The new note from the nested unwind
still appears before the listener-close failure.
The
[`schema-runtime-recursive-source-adt-validation`](../../examples/specification/run/schema-runtime-recursive-source-adt-validation/)
case checks a deep recursive mismatch path through the JSON command boundary.
The
[`generic-function-variance-command-rejected-json`](../../examples/specification/run/generic-function-variance-command-rejected-json/)
case checks that all whole-project variance blockers stop artifact generation,
Java launch, and user output before reachability can exclude the declaration.
The case in `examples/specification/run/selected-reachability/` checks that
an unreachable function with a semantic error does not block the entry.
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
