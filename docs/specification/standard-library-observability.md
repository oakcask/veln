---
role: specification
authority: normative
update-when: The standard-library Observe effect, observation handlers, JSON Lines schema, export destinations, direct buffered exporter construction, capacity, admission, draining, shutdown, or reports, exporter health, scoped span helpers, explicit task, channel-value, fan-in, or carrier context propagation, structured logging, named domain events, or observation data model changes.
specification-coverage: usage=#usage; behavior=#behavior; limits=#limits
---

# Standard-library Observability

The standard library provides a substitutable observation effect, scoped span
lifecycle, explicit child-task context propagation, an inspectable recording
handler, explicit channel-value context attachment, explicit fan-in parent and
link selection, explicit carrier context propagation, and call-site-aware
structured log helpers for four severities, named domain events, counter
increments, histogram samples, and a configured production metric-cardinality
policy with bounded health reporting. It provides a synchronous JSON Lines
handler with configured resource identity, scope identity, attribute limits,
destinations, and exporter health, plus a bounded buffered exporter with
an `Observe` handler, direct observation and span admission, health inspection,
and explicit shutdown operations.
Programs choose a lexical handler for the effect; the library does not select
an exporter implicitly.

## Usage

Import `observe`, `log`, `event`, `metric`, and `traced` from the standard package.
Supply optional trace context, a message, and an ordered list of typed
attributes to `log::debug`, `log::info`, `log::warning`, or `log::error`. Run
the call inside a lexical `Observe` handler:

```veln
use log from "std"
use observe from "std"

fn report() -> () effects [observe::Observe] callsite
	log::info(None, "ready", list_cons(observe::Attribute("attempt", observe::IntValue(1)), list_nil()))
end
```

Use `event::emit` for a named domain event. Supply optional trace context, a
stable event name, and an ordered list of typed attributes. The helper uses the
same `Observe` effect and lexical handlers as logging:

```veln
use event from "std"
use observe from "std"

fn completed() -> () effects [observe::Observe] callsite
	event::emit(None, "checkout.completed", list_cons(observe::Attribute("attempt", observe::IntValue(1)), list_nil()))
end
```

Use `metric::counter_increment` to record an integer increment and
`metric::histogram_sample` to record an integer sample. Supply optional trace
context, a stable metric name, the integer value, and an ordered list of typed
attributes:

```veln
use metric from "std"
use observe from "std"

fn measured() -> () effects [observe::Observe] callsite
	let attributes = list_cons(observe::Attribute("route", observe::StringValue("checkout")), list_nil())
	metric::counter_increment(None, "request.count", 1, attributes)
	metric::histogram_sample(None, "request.duration_ms", 17, attributes)
end
```

`Observe` has three operations: `start_span(SpanRequest) -> Span`,
`emit(Observation) -> ()`, and `finish_span(SpanFinish) -> ()`. `Span` is
opaque. Construct a request with a stable name, an optional parent
`TraceContext`, and an ordered list of linked `TraceContext` values. Pass an
empty list when the new span has no causal links. `observe::context(span)`
returns the context of a recording or exported span and returns `None` for a
no-op span.
`trace::in_span<effect E>` accepts a body of type
`fn(Span) -> Result<(), String> effects [...E]`. It starts the span, passes its
opaque handle to the body, forwards the callback effect row beside `Observe`,
and finishes the span with lexical deferred cleanup:

```veln
use observe from "std"
use trace from "std"

fn work(span: Span) -> Result<(), String> effects [stdio]
	stdio::println("working")
	Ok(())
end

fn traced_work() -> Result<(), String> effects [observe::Observe, stdio]
	trace::in_span(observe::SpanRequest("work", None, list_nil()), work)
end
```

Create a recording with `observe::new_recording(prefix)`, install
`observe::recording(recording)`, and call `observe::recorded(recording)` to
inspect its ordered entries. A read is a non-consuming sequential snapshot.
Repeated reads preserve the same prior entries. Later recording operations
append after that preserved prefix and continue identity allocation from the
same recording state. The prefix scopes deterministic trace and span identities
to that recording. The handler uses the monotonic clock, so a scoped
`host_effects::Clock` handler can supply deterministic readings in tests while
the unhandled production boundary reads the real host clock.

Install the public no-op handler when the program must discharge the effect
without retaining or exporting observations:

```veln
pub fn main() -> ()
	let _ = handle report() with observe::noop()
end
```

The recording and no-op handlers preserve the handled program's ordinary
result. They do not select behavior through process environment or system
properties.

Create a production policy with `observe::new_production(limit)` and install
`observe::production(policy)` at the outer execution boundary. The limit is
the maximum number of distinct metric series retained by that policy. A
negative limit is normalized to zero. Read its non-consuming
`observe::production_health(policy)` snapshot after or during handling:

```veln
let policy = observe::new_production(100)
let result = handle measured() with observe::production(policy)
match observe::production_health(policy)
	observe::ProductionHealth(series, admitted, dropped) => ()
end
```

This handler remains useful when an application needs admission without
export. To export synchronously, construct a `Resource`, an
`InstrumentationScope`, finite `ExporterLimits`, and a JSON Lines exporter.
Install `observe::json_lines(exporter)` at the application's outer effect
boundary. `observe::new_json_lines_default` writes records to standard error,
which keeps application standard output separate. `observe::new_json_lines`
accepts an explicit record destination and a separate diagnostic destination:

```veln
let limits = observe::ExporterLimits(32, 1024, 8, list_cons("password", list_nil()))
let exporter = observe::new_json_lines_default(
	observe::Resource("checkout", list_nil()),
	observe::InstrumentationScope("checkout.web", "1"),
	100,
	limits,
	"checkout",
)
let result = handle measured() with observe::json_lines(exporter)
```

The identity prefix namespaces host-generated trace and span identities. Test
support can inject deterministic identities through the scoped exporter host
adapter. An export is accepted only when its resource and
instrumentation-scope names are non-empty. The scope version and observation
names may be empty. Use `observe::span_request` to attach the call site to an
exported span request. `observe::exporter_health` reads a non-consuming health
snapshot. `observe::report_exporter_health` writes one
summary only to the configured diagnostic destination and returns whether that
write was accepted. A disabled diagnostic destination makes that call a
successful no-op. A rejected summary leaves the previously reported exporter
health unchanged, so reporting cannot recursively add its own failure.

`observe::ExportDestination::StandardError` writes and flushes the process standard error stream.
`observe::FileDestination(path)` creates the file when needed and appends
UTF-8 bytes without truncating prior records.
Diagnostic summaries use the separate `observe::DiagnosticDestination::StandardError`,
`observe::DiagnosticDestination::File(path)`, and
`observe::DiagnosticDestination::Disabled` choices. The disabled choice accepts a
summary without producing output and cannot be selected for observation
records.
The default constructor uses standard error for records and the disabled
destination for health summaries. The explicit constructor accepts these
choices independently for records and summaries.

For direct composition, `observe::apply_metric_cardinality` applies one
record to a production policy and returns whether that record is admitted.
`observe::export_observation` writes one observation without applying that
policy. `observe::start_export_span` writes a span-start record and returns its
span handle. `observe::finish_export_span` writes a finish record for a span
returned by `observe::start_export_span`. The `observe::json_lines` handler
combines these lower-level operations and is the ordinary installation route.

To construct a buffered exporter, call `observe::new_buffered_json_lines` with
the same resource, scope, metric limit, exporter limits, destinations, and
identity prefix as the explicit synchronous constructor, followed by a positive
record capacity. Match `BufferedJsonLines(exporter)` or
`InvalidCapacity(capacity)`. Submit log, event, counter, and histogram records
with `observe::buffered_export_observation`, inspect a non-consuming snapshot
with `observe::buffered_exporter_health`, and call
`observe::shutdown_buffered` after all producers finish. The buffered exporter
has no implicit scope-exit shutdown; a program can register the explicit call
with `defer` when its cleanup path consumes the report.
Install `observe::buffered_json_lines(exporter)` to route `Observe` operations
through the same bounded queue. The handler preserves the handled program's
ordinary results and consumes admission outcomes. Direct span users call
`observe::buffered_start_export_span`, match
`BufferedSpanStart(span, admission)`, and later call
`observe::buffered_finish_export_span(exporter, observe::finish(span))`.
Start and finish report separate admission outcomes.

Use `traced::spawn(context, body)` to start a child task whose callback needs
an explicit `observe::TraceContext`. The callback accepts that context as its
only argument and returns `Result<(), String>`. Its effect row is forwarded:

```veln
use observe from "std"
use traced from "std"

fn child(context: TraceContext) -> Result<(), String> effects [observe::Observe]
	# Supply context explicitly to observation helpers used here.
	Ok(())
end

fn start(context: TraceContext) -> Task<Result<(), String>> effects [observe::Observe, concurrency]
	traced::spawn(context, child)
end
```

The helper returns the ordinary task handle. `task::join` therefore returns
`Result<Result<(), String>, JoinError>`: the inner result is the callback
result, while the outer result retains ordinary task join and cancellation
behavior.

Use the public generic `Traced<A>` value when one channel must carry a payload
with an explicit trace context. After `use traced from "std"`, construct
`Traced(payload, context)`, send it through an ordinary channel, and match the
same constructor after receipt:

```veln
let values = channel::bounded<Traced<String>>(1)
let _ = channel::send(values.tx, Traced("work", context))
match channel::recv(values.rx)
	Some(Traced(payload, attached)) => log::info(Some(attached), payload, list_nil())
	None => ()
end
```

The receiver chooses how to use the attached context. An observation helper
receives it only when the program passes it explicitly.

For fan-in, choose one received context as the parent and put every other
causal input context that must be retained in the link list. Parentage is not
inferred from receive order or task creation:

```veln
let request = observe::SpanRequest(
	"consume",
	Some(chosen_parent),
	list_cons(other_input, list_nil()),
)
trace::in_span(request, consume)
```

Use `observe::inject_context` before an adapter sends trace context across a
process boundary. It returns a protocol-neutral `TraceCarrier` with optional
trace identity, span identity, and sampling fields. The adapter maps those
fields to its external protocol. On receipt, map the external fields back to a
carrier and call `observe::extract_context`:

```veln
let context = observe::TraceContext("trace-1", "span-2", false)
let carrier = observe::inject_context(context)
match observe::extract_context(carrier)
	Some(observe::TraceContext(trace_id, span_id, sampled)) => ()
	None => ()
end
```

Extraction returns `None` when any carrier field is absent or either identity
is empty. Callers must handle that result as absent context.

## Behavior

### Metrics

Each metric helper performs exactly one `emit` operation. A counter increment
produces `Observation::CounterIncrement` with a `CounterIncrementRecord`; a
histogram sample produces `Observation::HistogramSample` with a
`HistogramSampleRecord`. Both records preserve the supplied name, integer
value, attributes in order, and optional `TraceContext`. The distinct
observation variants preserve metric kind even when two records have the same
name and attributes.

Both helpers are call-site-aware. An ordinary call records the complete span
of its call expression. A call-site-aware wrapper forwards the outer caller's
location. The recording handler stores metric records in the same operation
order as log, event, and span entries. Repeated snapshots retain earlier
metric entries without consuming them.

### Production metric cardinality

Each production policy has an independent finite metric-series limit and
state. A series identity consists of the metric kind, metric name, and the
complete typed attribute multiset. Attribute order does not affect identity,
but duplicate multiplicity and `BoolValue`, `IntValue`, and `StringValue`
remain significant. The counter increment or histogram sample value, trace
context, and source location do not participate in identity.

The handler admits the first distinct series until the configured limit is
full. It continues to admit observations for every known series. It drops an
observation only when that observation has a previously unseen metric series
and the limit is full. A zero limit therefore drops every metric observation;
a negative configured value is treated as zero. Counter and histogram records
with the same name and attributes remain distinct series.

`ProductionHealth` reports the retained series count, admitted metric
observation count, and dropped metric observation count. Both observation
counts saturate at the maximum `Int` instead of overflowing. Reading health
does not consume or reset it. Metric decisions and health snapshots are
serialized across tasks that share the policy, and separately constructed
policies do not share state. If a task observes cancellation before it enters
the metric decision's commit phase, that decision leaves the policy state
unchanged; later metric emissions and health reads remain available. The
retained identity index never exceeds the normalized series limit, and health
uses a fixed number of scalar fields. Identity lookup uses a bounded ordered
index rather than scanning all retained series. Each emission or health read
uses its calling task as the scoped transaction owner: a policy creates neither
a permanent owner task nor an auxiliary task per operation. At most one policy
state token is acquired at a time. Caller-local commit markers can remain live
until their deferred cleanup runs after the token is published; their number
is not bounded independently of active calls. Cancellation before the commit
phase restores the acquired token before the operation exits.

Dropping a metric returns normally and does not change the handled body's
result. Logs, events, span starts, and span finishes remain accepted terminal
operations and do not change metric cardinality or health. A production span
has no recording context, as with a no-op span.

### Named domain events

`event::emit` performs exactly one `emit` operation. The emitted
`Observation::Event` contains an `EventRecord` with the supplied stable name,
the supplied attributes in order, the supplied optional `TraceContext`, and
one `SourceLocation`. The attribute values have the same typed scalar forms as
log attributes. Empty attributes and absent context are preserved as `Nil` and
`None`.

The helper is call-site-aware. An ordinary caller records the complete span of
its call expression. A call-site-aware wrapper forwards its hidden source
location, so the event identifies the outer user call rather than the helper
implementation. The source path follows the canonical relative-source rules
of [Call-site Declarations](call-site-declarations.md).

### Structured log records

Each log helper performs exactly one `emit` operation. The emitted
`Observation::Log` contains the stable name `log`, the helper's severity, the
supplied message, the supplied attributes in order, the supplied optional
`TraceContext`, and one `SourceLocation`.

| Helper | Emitted severity |
| --- | --- |
| `log::debug` | `Severity::Debug` |
| `log::info` | `Severity::Info` |
| `log::warning` | `Severity::Warning` |
| `log::error` | `Severity::Error` |

An attribute value is exactly one of `BoolValue(Bool)`, `IntValue(Int)`, or
`StringValue(String)`. A trace context contains its trace and span identity
strings and Boolean sampling state. The recording handler preserves these
values. The JSON Lines handler applies its configured attribute policy during
export.

Each log helper is call-site-aware. An ordinary caller records the complete
span of its call expression. A call-site-aware wrapper forwards its own hidden
source location, so the observation identifies the outer user call rather than
the helper implementation. The path follows the canonical relative-source
rules of [Call-site Declarations](call-site-declarations.md).

### No-op handler

`observe::noop()` handles every `Observe` operation and has no retained host
effect. It discards each emitted observation and each span finish. A span start
returns an opaque span value, so the operation is total. Programs cannot
construct or pattern-match the span representation. They can call
`observe::context` to inspect its optional recording context; the accessor
returns `None` for a no-op span. Installing the handler preserves the handled
program's result and opens no output destination. Counter increments and
histogram samples follow the same discard rule.

### Synchronous JSON Lines export

The JSON Lines handler applies metric-cardinality admission to the original
metric kind, name, and complete typed attribute multiset. It does this before
redaction, truncation, or attribute-count limits. A rejected unseen metric
series produces no line. Every accepted log, event, counter, histogram,
span-start, and span-finish operation attempts exactly one synchronous write
of one versioned JSON object followed by `\n`. Accepted operations consume
handler sequence values in operation order, including a write that the
destination rejects.

The interoperable record contract is checked by
[`json-lines-record.schema.json`](../../crates/veln-stdlib/schemas/observability/v1/json-lines-record.schema.json).
It contains the observation kind and name, wall-clock seconds and nanoseconds,
handler sequence, nullable severity and trace/span identity, ordered links,
source, nullable task identity, typed attributes, resource identity,
instrumentation-scope identity, cumulative cardinality and exporter failure
facts, and per-record attribute facts. Log records add `message`; metric
records add `value`. The current host does not expose a stable task identity,
so it encodes `task_id` as `null`.

The diagnostic health summary has a separate closed contract in
[`json-lines-exporter-health.schema.json`](../../crates/veln-stdlib/schemas/observability/v1/json-lines-exporter-health.schema.json).
An enabled, accepted call to `observe::report_exporter_health` writes exactly
one object followed by one `\n`. The object has no fields beyond this table:

| Field | Value |
| --- | --- |
| `schema_version` | The integer `1`. |
| `kind` | The string `exporter_health`. |
| `failed_exports` | The cumulative invalid or capacity-rejected export admissions, failed record-destination attempts, and accepted buffered records left unsettled by interrupted shutdown. |
| `dropped_attributes` | The cumulative attributes omitted by count limits. |
| `truncated_attributes` | The cumulative names and values shortened by size limits. |
| `redacted_attributes` | The cumulative values replaced by the redaction policy. |
| `metric_series` | The current retained metric-series count. |
| `admitted_metric_observations` | The cumulative admitted metric observations. |
| `dropped_metric_observations` | The cumulative metric observations rejected by cardinality admission. |

Every counter is a non-negative Veln `Int` and can reach the maximum signed
64-bit value. `Disabled` accepts the call without output. A
diagnostic write rejection returns `false`, leaves these health values
unchanged, and does not retry through `Observe`.

The exporter captures the cumulative admitted and dropped metric-observation
facts while it assigns each record's handler sequence. Across records from one
exporter in ascending sequence order, neither fact decreases, including when
concurrent metric decisions reach export in a different order. A rejected
metric series produces no record, but its dropped fact is visible in records
whose sequence is assigned after that decision commits.

The schema requires non-empty resource and instrumentation-scope names and
non-empty trace, span, and optional parent-span identities. It also requires
non-negative source lines and columns. The export boundary additionally
requires non-negative source offsets even though offsets are not encoded.
Compiler-produced locations and production-generated identities satisfy these
constraints. The exporter rejects a directly constructed value or scoped
generated identity that violates one of them before it calls the record
destination. It does not substitute an invented causal or resource identity.

Attribute count limits apply independently to observation and resource
attribute lists. Negative limits normalize to zero. String size is measured
in JVM UTF-16 code units. The size limit applies to every retained observation
and resource attribute name and to every retained, non-redacted `StringValue`
payload. Each name or value beyond the limit is shortened to the configured
size and increments `truncated`; one attribute can therefore add two to that
fact. Attributes after the count limit are omitted and increment `dropped`.
Redaction matching uses the original attribute name before name shortening. A
matching value is replaced by the fixed string `[REDACTED]` until the finite
redaction limit is reached and increments `redacted`. The encoded facts
aggregate changes to both observation and resource attributes.

A validation rejection, record-destination rejection, or ordinary runtime
failure from the destination increments `failed_exports` and leaves the handled
application's ordinary result unchanged. Task cancellation remains an abrupt
task outcome. Each rejected attempt consumes its handler sequence value.
A validation rejection does not call the destination and does not add dropped,
truncated, or redacted attribute facts. Handler-driven metric-cardinality
admission still occurs before export validation. A rejected span start retains
its allocated identity state and returns its span handle; finishing a handle
that contains an invalid identity is a separate rejected export attempt. A
diagnostic-summary rejection is instead exposed as the `false` result of
`observe::report_exporter_health` and does not change that counter.
The cumulative failed, dropped, truncated, and redacted health totals saturate
at the maximum `Int`. Health reads do not consume those totals. Saturation does
not prevent a later export or health read. Export and health-summary writes do
not perform `Observe`, so a failure cannot recursively create telemetry.

Every direct or handler-driven export validates all public `SourceLocation`
components before encoding. A dependency `package` uses the
[portable package identity](package-snapshots.md#portable-package-identity)
domain and retains its exact spelling, including punctuation such as
`acme:lib`. The empty workspace identity and embedded `std` identity also
remain valid.

`module` is a logical path whose non-empty segments are separated by `::`; it
is validated independently of host filesystem syntax. `file` uses the pinned
portable source-path domain specified by
[package snapshot capture](package-snapshots.md#filesystem-capture-and-exclusions),
whether it is a package-relative path or a compiler-produced canonical virtual
name. Validation does not consult the host filesystem. An invalid package,
module, or file becomes `<invalid-source>` without changing valid components
of the same location. Module validation rejects slash, backslash, traversal,
empty-segment, NUL, and stray-colon spellings. It preserves canonical values
such as nested module `a::b` and its slash-separated package-relative file.
Equivalent source trees at different absolute roots therefore encode the same
source identity.

### Direct exporter operations

`observe::apply_metric_cardinality(production, record)` returns `true` for a
non-metric observation, a known metric series, or a new series admitted below
the configured limit. It returns `false` for an unseen series after the limit
is full. Metric calls update the same admitted, dropped, and retained-series
state read by `observe::production_health`.

`observe::export_observation(exporter, record)` synchronously writes the
matching log, event, counter, or histogram record. It does not apply
metric-cardinality admission. A direct caller that needs the handler's metric
policy must call `observe::apply_metric_cardinality` first and export only an
admitted record.

`observe::start_export_span(exporter, request)` allocates the span identities,
writes the span-start record, and returns a span whose context is available
through `observe::context`. A located request created by
`observe::span_request` supplies the call site; an ordinary `SpanRequest`
produces the exporter fallback source. `observe::finish_export_span` writes a
span-finish record only when its `SpanFinish` contains an exporter span. Other
span representations are accepted as a no-op. Each direct start, finish, or
observation export uses the same sequence, destination, attribute-limit, and
failure-health rules as handler-driven export.

### Buffered JSON Lines export

`new_buffered_json_lines` rejects zero and negative capacity before it starts a
worker or performs destination I/O. Every positive `Int` is a valid logical
record bound. Capacity counts accepted records until their destination attempt
completes, including the record currently in flight. It does not bound record
bytes.

An open exporter returns `Accepted`, `Full`, or `InvalidRecord` from
`buffered_export_observation`. An invalid record and a valid record submitted at
capacity each increment `failed_exports` once without performing destination
I/O. A valid record below capacity is captured and accepted without waiting for
its destination attempt. Accepted records use their admission order for
sequence allocation and destination attempts. The exporter makes one
destination attempt at a time, releases the record's slot only after that
attempt completes, and preserves that order while draining. A record accepted
while the preceding destination attempt settles is drained without requiring
another submission or a shutdown call to wake the worker. Direct metric
submission does not apply metric-cardinality admission.
After the queue becomes idle, each later submission can wake the same worker
without retaining drain stack frames from earlier idle-to-wake cycles. Worker
stack use therefore does not grow with the number of completed idle cycles.

The first `shutdown_buffered` call closes admission. Concurrent shutdown callers
join the same closing transition, drain, and optional summary attempt. They
receive the same frozen report. A submission that loses the close race returns
`Closed` without allocating a sequence or changing exporter health. A
submission that commits first remains accepted and participates in the shared
drain.

Without interruption, shutdown waits until every accepted record has one
completed destination attempt. A destination rejection or ordinary Veln runtime failure
completes that record's single attempt, increments `failed_exports` once, and
does not prevent the worker from attempting later accepted records. The counter
saturates at the maximum `Int`. The exporter does not retry the record, and the
failure does not change the handled application's ordinary result. Task
cancellation and contract failure remain abrupt task outcomes rather than
exporter rejections.

Cancellation of any caller waiting for the shared transition preserves that
caller's cancellation and interrupts the transition. Interruption atomically
revokes new record and summary calls, counts every queued or unresolved record
once in saturating `failed_exports`, and wakes the other shutdown callers with
one frozen `Interrupted` report. The frozen health includes each metric-series
admission that commits before interruption freezes the exporter state. If
interruption freezes the exporter before the worker starts, every queued record
is counted as unresolved, the other shutdown callers receive the frozen report,
and later worker progress cannot start a record or summary call. If
interruption wins after the worker prepares a record call but before destination
invocation begins, the destination is not invoked and the record is counted as
unresolved. An unresolved record host call that already began can finish after
that report returns, but its completion cannot change health, release or retry
work, start another record, or start the summary. A record call contract failure
propagates through the shutdown caller. The worker's cleanup still applies the
same interrupted accounting and freezes the report for later shutdown and
health calls; it does not attempt later records or the summary.

An already-started record or summary host call can append destination bytes
after interrupted shutdown returns. The call can have committed only a prefix
of its bytes when interruption freezes the report. Counting an unsettled record
in `failed_exports` accounts for its unresolved outcome; it does not prove that
the destination received no bytes, that it received no complete record, or that
any bytes were lost.

After all record attempts, shutdown handles the diagnostic destination once.
The disabled destination performs no write and reports `Disabled`. An
enabled destination reports `Accepted` when it accepts the summary and
`Rejected` when it rejects the write or raises an ordinary Veln runtime
failure. The summary attempt follows every record attempt, including when the
record and diagnostic destinations identify the same output. A rejected
summary does not change exporter health. A contract-failing summary attempt is
a rejected unconfirmed attempt. The contract failure propagates through the
shutdown caller, while worker cleanup freezes `Interrupted` with `Rejected`
for later shutdown and health calls and does not retry the summary.

If interruption wins after the worker prepares an enabled summary call but
before destination invocation begins, the destination is not invoked and the
frozen outcome is `NotAttempted`.

| Interruption point | Frozen summary outcome |
| --- | --- |
| Before an enabled summary call starts | `NotAttempted` |
| During a summary call whose completion is not confirmed | `Rejected` |
| After the exporter is closed | The already frozen outcome is unchanged. |

An already-started summary call can complete after interrupted shutdown
returns. Its late completion cannot change the report or health and cannot
start another call. Once a record or summary host call has confirmed its result,
interruption preserves that confirmed outcome. An interruption request that
loses to normal completion has no exporter effect, while the canceled caller
still exits through task cancellation.

Normal shutdown freezes and returns
`BufferedShutdownReport(Completed, health, summary_outcome)`. The frozen health
is the snapshot encoded by an enabled summary attempt. Later shutdown calls
return the same report without another record or summary attempt.
`buffered_exporter_health` is non-consuming and returns that frozen health after
completion. The worker retains the scoped observation-destination provider
active at construction, even if submission and shutdown occur after that scope
exits.

The buffered `Observe` handler applies metric-cardinality admission before
record validation and capacity admission. A cardinality rejection emits no
record and consumes no sequence. A series admitted by cardinality remains in
the exporter policy when queue capacity later rejects its record. Direct
`buffered_export_observation` continues to leave cardinality decisions to its
caller.

Every handler or direct observation or span submission that reaches open-export
queue admission participates in one total admission order. A submission that
completes before another submission begins precedes it in that order.
Overlapping submissions can take either order. The admission order assigns
sequence values to accepted and rejected submissions and is the FIFO order for
destination attempts of accepted submissions.

Queue admission validates before it checks capacity. An invalid submission at
capacity therefore returns `InvalidRecord`, not `Full`. Both outcomes consume a
sequence and increment `failed_exports`, but neither commits dropped,
truncated, or redacted attribute facts. Later accepted records expose the
resulting sequence gaps. Immediate results that do not reach queue admission
are outside the admission order. These include cardinality rejection and a
buffered finish request that does not contain an exporter span.

`buffered_start_export_span` allocates and returns a span even when its start
record is invalid, the queue is full, or the exporter is closed. Its
`BufferedSpanStart` result reports that start admission. Finishing the returned
handle makes a new admission attempt. It can succeed after an invalid or full
start. It returns `Closed` without changing the frozen exporter state after a
closed start. Start validation includes the request's link contexts, while the
finish record contains only the returned span's own identity and source. An
invalid link can therefore reject the start without invalidating that span's
context or its later finish. The buffered handler uses these operations while
retaining the `Observe` operation results.
`buffered_finish_export_span` immediately returns `InvalidRecord` when its
`SpanFinish` contains a no-op or recording span. This result performs no
destination attempt, allocates no sequence, and leaves exporter health
unchanged. In contrast, the synchronous `finish_export_span` accepts those span
representations as a no-op.
If trace- or span-identity generation is cancelled or raises a runtime failure
before allocation commits, the exporter restores the uncommitted identity
candidate. A later span start can allocate that candidate, and the aborted
attempt does not change exporter health.

One buffered exporter is shared by child tasks that inherit its active handler.
Nested handlers restore the outer exporter when the inner scope exits.
Separately constructed exporters do not share sequence, span-allocation,
cardinality, health, or queue state. Each worker retains the scoped host
observation-exporter adapter active when that exporter was constructed; without
an adapter, it uses the real configured host destination.

### Span lifecycle and recording

A root span receives a trace identity and a span identity from its recording.
A request with a parent context retains the parent's trace identity, records
the parent's span identity, and receives a distinct span identity. The parent
context and link list are independent request fields: zero links is valid, and
the recording preserves linked trace and span identities in caller-supplied
order. Each recording allocates identities in order from its caller-supplied
prefix and retains state in its own channel-backed scope. If a recording's
next span-identity candidate equals the supplied parent span identity, the
handler skips that candidate without changing the sampling state inherited
from the parent. Children accepted by one recording therefore remain distinct
from their parent and siblings. This local guarantee does not make identities
globally unique across unrelated recordings or processes.
A no-op span has no recording context, so `observe::context` returns `None`
for it.

`trace::in_span` registers the matching finish immediately after start. The
finish runs exactly once after a normal `Ok` return, after an `Err` result that
the caller propagates, and while a contract or runtime failure unwinds the
body. An existing abrupt failure remains primary. The finish entry uses the
same trace and span identities as its start entry.

`observe::recorded` returns a sequential snapshot in operation order without
consuming entries or resetting the next identity. A later snapshot includes
the preserved prefix followed by entries from subsequent recording operations.
`SpanStarted` exposes the name, trace identity, span identity, optional parent
span identity, ordered link contexts, and monotonic millisecond reading.
`SpanFinished` exposes the matching identities and finish reading. `Emitted` retains an emitted
observation alongside span entries, so one recording preserves the order
across all three `Observe` operations.

### Explicit fan-in context

A consumer selects parentage by placing one `TraceContext` in the optional
parent field of `SpanRequest`. It retains other causal inputs by placing their
contexts in the request's link list. The selected parent determines the new
span's trace identity. Linked contexts do not affect parentage or identity
allocation. The recording handler keeps parent and links in distinct fields,
including an empty link list.

The selection is explicit and independent of channel arrival order and worker
creation context. Starting and finishing the span preserve the body's ordinary
result. Repeated recording snapshots preserve the same parent and links without
consuming them. Raw task and channel operations continue to perform no implicit
observation-context propagation.

### Explicit child-task context

`traced::spawn` creates an ordinary child task through the task API and passes
the supplied `TraceContext` unchanged to its callback. The callback's effects
remain part of the helper's effect row. A scoped observation handler active at
task creation is inherited under the ordinary task-handler rule, so a child
record can retain the context when the callback explicitly supplies it to a
log or observation helper.

The helper does not create a span, allocate identifiers, install a handler, or
infer ambient context. Raw `task::spawn`, `task::spawn_with`, and channel
operations do not attach observation context implicitly. A program can pass a
`TraceContext` explicitly through the ordinary context argument of
`task::spawn_with`; `traced::spawn` provides the named observability helper for
that pattern.

### Explicit channel-value context

`Traced<A>` is an ordinary public generic value with one public constructor,
`Traced(value: A, context: TraceContext)`. Construction preserves the payload
and context unchanged. Matching the constructor returns those same two values.
The wrapper performs no effect and does not alter channel ordering, closure,
blocking, or failure behavior.

A long-lived worker can receive several `Traced<A>` values and select the
context attached to each value independently. Receiving or sending an
unwrapped `A` does not add a context, even when the task inherited an active
observation handler. Raw channel and task operations do not inspect payloads,
infer ambient context, or apply a context to later observations.

### Explicit carrier context

`TraceContext` contains an opaque trace identity string, an opaque span
identity string, and a Boolean sampling state. `inject_context` copies all
three values into the corresponding `TraceCarrier` fields. It performs no
effect and selects no external encoding.

`extract_context` returns a context only when the carrier has all three fields
and both identity strings are non-empty. A successful extraction preserves
the two identities and the sampling state unchanged. A missing field or empty
identity returns `None`; malformed carrier data therefore does not produce a
valid context. Injection does not validate a directly constructed context, so
injecting an empty identity and then extracting it also returns `None`.

A recording root span uses `true` as its sampling state. A recording child
span inherits its parent's sampling state. Carrier injection and extraction
do not create spans, allocate identities, install handlers, or make context
ambient. Raw task and channel operations remain unchanged.

## Limits

Metric query APIs, asynchronous metric callbacks, automatic shutdown flushing,
and external telemetry-protocol adapters are not available. Interrupted
shutdown has no hard deadline and does not guarantee cancellation of an
already-started host call. Without caller interruption, an uninterruptible
destination can block normal shutdown indefinitely. Process or machine
termination can prevent both cleanup and unsettled-record accounting. The
synchronous and buffered exporters have no retry or durable-audit guarantee.
The production metric-cardinality identity bound counts series rather than the
bytes in their names and attributes. The standalone cardinality handler does
not retain or export accepted observations. The no-op handler does not record,
enrich, buffer, export, or report observations. `trace::in_span` currently
accepts only a body returning `Result<(), String>`, while forwarding that
body's effect row; it does not define rescue or exception recovery.
`traced::spawn` has the same callback-result restriction. `Traced<A>` does not
provide send, receive, fan-in, or context-selection helpers and does not
propagate context through raw task or channel operations.

`TraceCarrier` is a normalized library representation, not an external wire
format. External adapters remain responsible for protocol-specific field
names, serialization, identifier syntax and width, and malformed-input
decoding before constructing a carrier. Carrier extraction validates only
field presence and non-empty identities. Direct construction of
`TraceContext` does not perform validation.

An unhandled `Observe` effect follows the ordinary nominal-effect runnable
boundary in [Effects](effects.md): a runnable entry must handle it before
execution. Span handles and finish values remain opaque. Deferred finish has
the lexical cleanup limits in [Execution Boundary](execution.md#cleanup-limits):
process or machine termination can prevent it from running.

## References

- Standard-library API coverage:
  [`observe.test.veln`](../../crates/veln-stdlib/veln/observe.test.veln) and
  [`log.test.veln`](../../crates/veln-stdlib/veln/log.test.veln), named event
  coverage in
  [`event.test.veln`](../../crates/veln-stdlib/veln/event.test.veln), metric
  coverage in
  [`metric.test.veln`](../../crates/veln-stdlib/veln/metric.test.veln), plus scoped
  span lifecycle coverage in
  [`trace.test.veln`](../../crates/veln-stdlib/veln/trace.test.veln), carrier
  context coverage in `observe.test.veln`, and explicit task-, channel-value-,
  and fan-in-context coverage in
  [`traced.test.veln`](../../crates/veln-stdlib/veln/traced.test.veln).
- JSON Lines API, ordering, limit, cardinality, and failure-health coverage:
  [`observe.test.veln`](../../crates/veln-stdlib/veln/observe.test.veln), with
  scoped fakes in `observe_export_test.veln`.
  The checked record and exporter-health schemas, six captured encoder records,
  and one real diagnostic summary are owned by
  [`observability-schema.test.mjs`](../../workflow-scripts/observability-schema.test.mjs)
  and the
  [`observability-json-lines-encoder`](../../examples/specification/run/observability-json-lines-encoder/)
  and
  [`observability-json-lines-host-boundary`](../../examples/specification/run/observability-json-lines-host-boundary/)
  JVM integration cases. They check every record kind, both closed object
  shapes, exact JSON Lines framing, `Int` counter bounds, limit facts,
  schema-invalid export rejection, portable hostile-source replacement, and
  preservation of package, nested logical module, and package-relative file
  identity.
- Buffered constructor, direct and handler admission, span start and finish,
  identity-allocation recovery after cancellation and runtime failure,
  cardinality ordering, sequence gaps, child-task sharing, nested-scope
  restoration, independent state, ordered drain, repeated idle-to-wake stack
  use, concurrent shutdown, waiter interruption before worker startup, exact
  unsettled accounting, late record and summary completion, enabled accepted
  final summary, completed-report, repeated shutdown, contract-failure
  propagation through a joining shutdown caller, frozen report and health
  delivery to concurrent observers, and absence of a post-failure return or
  retry is in `observe.test.veln`,
  with scoped destination and barrier
  support in
  [`observe_test.veln`](../../crates/veln-stdlib/veln/observe_test.veln).
  The
  [`observability-buffered-json-lines-host-boundary`](../../examples/specification/run/observability-buffered-json-lines-host-boundary/)
  case checks handler-driven ordered worker drain and the final summary through
  the real JVM file destination. Its capture is also validated by
  `observability-schema.test.mjs`.
- Production index boundary coverage:
  [`effect_boundary_policy.rs`](../../crates/veln-backend-jvm/src/tests/effect_boundary_policy.rs)
  checks bounded indexed state and the absence of owner tasks, while
  [`java_helpers_and_mapping.rs`](../../crates/veln-backend-jvm/src/tests/java_helpers_and_mapping.rs)
  checks the private adapter mappings.
- Public task-context execution evidence:
  [`observability-traced-task-context`](../../examples/specification/run/observability-traced-task-context/).
- Public channel-value context execution evidence:
  [`observability-traced-channel-context`](../../examples/specification/run/observability-traced-channel-context/).
- Call-site and effect-dispatch execution evidence:
  [`observability-log-severities`](../../examples/specification/run/observability-log-severities/)
  and
  [`observability-event-callsite`](../../examples/specification/run/observability-event-callsite/).
- Public metric-module and recording-handler execution evidence:
  [`observability-metric-recording`](../../examples/specification/run/observability-metric-recording/).
- Public no-op handler execution evidence:
  [`observability-noop-handler`](../../examples/specification/run/observability-noop-handler/).
- Runtime-failure cleanup and primary-failure evidence:
  [`observability-span-runtime-failure-human`](../../examples/specification/run/observability-span-runtime-failure-human/)
  and
  [`observability-span-runtime-failure-json`](../../examples/specification/run/observability-span-runtime-failure-json/).
