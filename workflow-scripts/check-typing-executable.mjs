import { spawnSync } from "node:child_process";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const model = "docs/specification/typing/typing-executable.pl";
const tests = "docs/specification/typing/typing-rules-export-tests.pl";

export function checkTyping(run = spawnSync) {
  for (const [stage, ...args] of [
    ["Fixture check", model, "--", "--check"],
    ["Rule projection tests", tests, "-g", "run_tests", "-t", "halt"],
    ["Comparison and divergence tests", "docs/specification/typing/typing-comparison-tests.pl", "-g", "run_tests", "-t", "halt"],
    ["Markdown generation", model, "--", "--rules"],
  ]) {
    const { error, status } = run("swipl", ["-q", "--on-error=halt", "-f", "none", "-s", ...args], {
      cwd: root,
      timeout: 30_000,
      stdio: "inherit",
    });
    if (error?.code === "ENOENT") {
      throw new Error("Install SWI-Prolog (swipl) to check the executable typing rules.");
    }
    if (error || status !== 0) {
      const reason = error ? `: ${error.message}` : "";
      throw new Error(`${stage} failed${reason}. Compare the reported rule or fixture with Compatibility and limits in docs/specification/types.md. Fix the model, fixture or projection so the executable and readable rules agree.`);
    }
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    checkTyping();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
