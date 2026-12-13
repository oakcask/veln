* This project is experimental; maintaining backward compatibility is not required.
* Do not write machine-specific absolute filesystem paths in repository files.
* When designing, changing, or reviewing a public standard-library API, including
  prelude names, package exports, and compiler-known host calls, use
  `$stdlib-api-design` and follow `docs/reference/standard-library-api-design.md`.
* Test standard-library API behavior in `crates/veln-stdlib/veln/` companion
  tests. Toolchain cases must target an independently identified CLI, compiler,
  backend, or host-integration contract, not substitute for stdlib coverage.
  When adding, changing, or reviewing such tests, follow the test placement
  policy in `docs/reference/toolchain-test-harness.md`.
* Use `$unit-test-design` when adding, consolidating, or reviewing Rust tests or Veln companions, not toolchain cases.
* Deterministic effect tests must inject scoped fake handlers written in Veln
  through separate test support. Production handlers use real host effects by
  default and must not branch on environment variables or system properties to
  select test behavior. Genuine process-environment operations and diagnostic
  output destinations remain permitted.
* When implementing, changing, or reviewing effect handlers, host effect
  boundaries, or deterministic effect test support, use
  `$effect-handler-maintenance`.
* Name repository-maintenance Cargo packages `veln-repo-*` and place them
  under `tools/`. Reserve other `veln-*` package names for toolchain components.
  Check workspace naming and placement with
  `bash scripts/agent-test -p veln-repo-workflow-scripts package_layout`.
* Do not write calendar dates in durable documentation, source, comments, or
  filenames unless testing date-pattern behavior or preserving an externally
  defined identifier such as a URL. Machine-maintained cache metadata may use
  dates when its schema or freshness logic requires them.
* Treat `docs/specification/` as the source of current implemented behavior.
  Use the documentation and proposal skills for placement and lifecycle rules.
* When designing, changing, or reviewing source syntax or its canonical
  formatting, follow `docs/reference/source-syntax-design.md` for expression
  and block forms, token boundaries, scope semantics, and review evidence.
* When designing, changing, or reviewing typing, inference, or admission behavior, use `$typing-executable-specification`.
* When selecting, implementing, completing, reviewing, or cleaning up proposal
  work, use `$proposal-implementation-audit`.
* When adding, moving, classifying, or reorganizing documentation, or changing
  documentation routes or metadata, use `$docs-progressive-disclosure`.
* When creating, substantially revising, or reviewing any document that
  specifies behavior, including proposals, design notes, and reference material, use
  `$verifiable-specification-writing`.
* When adding or changing human diagnostics, keep the primary message focused
  on the specific failed fact at the reported span. Put causes, provenance,
  repair hints, and other related locations in `related` notes, and add human
  output coverage when related context is expected.
* When adding or changing CI-visible messages, make the required action and why
  it matters clear; use `$ci-message-policy`.
* When adding, changing, or reviewing GitHub Actions workflow design, use
  `$github-actions-design`.
* When investigating slow tests or changing analysis code that processes large
  generated inputs, use `$performance-regression-audit` before reporting the
  work complete.
* When running broad tests, stress cases, generated-input tests, or analysis
  commands that may process large inputs, use `$agent-safe-local-runs`.
