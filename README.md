# Veln

Veln is an experimental programming language and toolchain for
AI-agent-assisted programming. It combines explicit public interfaces, typed
effects, contracts, and typed holes with diagnostics and repair tools that
people and coding agents can use together.

The compiler and tools are written in Rust. Programs run on the JVM. The
language and toolchain are evolving; backward compatibility is not guaranteed.

## Try it

Install from the repository root with:

- Rust and Cargo, using the stable toolchain in `rust-toolchain.toml`.
- JDK 25 or newer, with both `javac` and `java` on `PATH`.
- SWI-Prolog (`swipl`) to generate the embedded language reference during builds.
  The installed `veln` binary does not require SWI-Prolog.

```sh
cargo install --locked --path crates/veln-cli
```

Ensure Cargo's installation bin directory is on `PATH`, then verify the
installation with `veln --version`.

Save this as `hello.veln`:

```veln
pub fn main() -> () effects [stdio]
	stdio::println("hello from veln")
end
```

Check and run it:

```sh
veln check hello.veln
veln run main hello.veln
```

The program prints:

```text
hello from veln
```

The `main` function declares its public signature and its `stdio` effect.
Try the [order desk](examples/order_desk/README.md) for a Veln HTTP/2
backend with a TypeScript browser UI. More executable examples are in
[examples/specification/](examples/specification/).
The [three-node distributed KVS](examples/distributed_kvs/README.md) demonstrates
Raft replication, binary-schema RPCs over HTTP/2, and process-crash recovery.

## Language and tooling

- **Explicit boundaries:** public function signatures and effect declarations
  describe interfaces; effect handlers scope how operations are handled.
- **Contracts and partial programs:** preconditions, postconditions, and typed
  holes express requirements and give tools context for unfinished code.
- **Diagnostics and repairs:** JSON output, diagnostic explanations, and repair
  previews support automated feedback and source changes.
- **Editor and agent integration:** the CLI includes LSP and MCP servers; a
  VS Code extension lives in [editors/vscode/](editors/vscode/).

See the [language specification](docs/specification/README.md) for current
behavior and limits.

## Commands

After installation, view top-level help from any directory:

```sh
veln --help
```

| Command | Purpose |
| --- | --- |
| `veln check --json hello.veln` | Check source and emit structured diagnostics. |
| `veln fmt hello.veln` | Format source files. |
| `veln run main hello.veln` | Run the selected entry function. |
| `veln test .` | Run tests in the current package directory. |
| `veln doc .` | Generate documentation for the current package directory. |
| `veln repair --dry-run --json hello.veln` | Preview repair candidates. |
| `veln explain --list` | List diagnostics with built-in explanations. |
| `veln metrics --json .` | Report source dependency metrics for the current package. |
| `veln package lock` | Write `veln.lock` for a package with a `veln.toml` manifest. |
| `veln lsp` | Start the language server on stdio. |
| `veln mcp` | Start the MCP server on stdio. |

Run the examples that use `.` from the
[package root](docs/specification/command-analysis.md#shared-command-analysis)
to select the whole package. From a subdirectory, `.` names that directory
without changing the package root. For [`metrics`](docs/specification/command-metrics.md#selection-and-partial-analysis),
the path selects module subjects; dependency analysis still uses the whole
project graph.
Use `veln <command> --help` for arguments and options.

## Documentation

- [Documentation index](docs/README.md): choose a task or subject.
- [Current specification](docs/specification/README.md): implemented language,
  command, runtime, and integration behavior.
- [Proposals](docs/proposals/README.md): planned or incomplete work.
- [Reference](docs/reference/README.md): rationale, source support, and repository
  policies.

For repository changes, start with [AGENTS.md](AGENTS.md). Use
`bash scripts/agent-test` to run the Rust workspace tests with time and memory
limits, or pass Cargo test arguments to select a smaller suite.

For bounded parser and semantic fuzz smoke campaigns, see
[Compiler fuzz smoke](tools/veln-repo-fuzz/README.md).
