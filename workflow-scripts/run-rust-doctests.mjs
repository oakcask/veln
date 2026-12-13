import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { resolve } from "node:path";

export function doctestArguments(matrix) {
  if (!Array.isArray(matrix.include) || matrix.include.length === 0) throw new Error("Doctests require a nonempty Rust test matrix; check planner outputs.");
  const packages = new Set();
  for (const row of matrix.include) {
    if (typeof row.packages !== "string" || !/^[a-zA-Z0-9_][a-zA-Z0-9_-]*( [a-zA-Z0-9_][a-zA-Z0-9_-]*)*$/.test(row.packages)) throw new Error("Doctests require exact package names from the planner.");
    for (const name of row.packages.split(" ")) packages.add(name);
  }
  return ["scripts/ci-run", "cargo", "test", "--locked", ...[...packages].sort().flatMap((name) => ["-p", name]), "--doc", "--", "--test-threads=1"];
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const result = spawnSync("bash", doctestArguments(JSON.parse(process.env.RUST_TEST_MATRIX)), { stdio: "inherit" });
  if (result.error) throw result.error;
  process.exitCode = result.status ?? 1;
}
