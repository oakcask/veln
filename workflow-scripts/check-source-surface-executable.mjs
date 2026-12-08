import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const repoRoot = fileURLToPath(new URL("..", import.meta.url));
const spec = "docs/specification/source-surface-executable.pl";
const projectionTests = "docs/specification/source-surface-grammar-export-tests.pl";

for (const args of [
  ["-q", "-s", spec, "--", "--check"],
  ["-q", "-s", projectionTests, "-g", "run_tests", "-t", "halt"],
  ["-q", "-s", spec, "--", "--grammar"],
]) {
  const result = spawnSync("swipl", args, {
    cwd: repoRoot,
    encoding: "utf8",
    timeout: 60_000,
    maxBuffer: 4 * 1024 * 1024,
  });
  if (result.error || result.status !== 0) {
    process.stderr.write(result.stderr ?? "");
    console.error(
      result.error?.code === "ENOENT"
        ? "Install SWI-Prolog (swipl) before checking or building Veln; the executable grammar generates the embedded language reference."
        : "Fix the executable grammar or its projection before building Veln; grammar output must preserve the recognition rules and conditions.",
    );
    process.exit(result.status || 1);
  }
}
console.log("Executable source-surface fixtures and rule-derived grammar are valid.");
