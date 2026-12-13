import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { resolve } from "node:path";

export function doctestArguments(matrix, metadata) {
  if (!Array.isArray(matrix.include) || matrix.include.length === 0) throw new Error("Doctests require a nonempty Rust test matrix; check planner outputs.");
  const packages = new Set();
  for (const row of matrix.include) {
    if (typeof row.packages !== "string" || !/^[a-zA-Z0-9_][a-zA-Z0-9_-]*( [a-zA-Z0-9_][a-zA-Z0-9_-]*)*$/.test(row.packages)) throw new Error("Doctests require exact package names from the planner.");
    for (const name of row.packages.split(" ")) packages.add(name);
  }
  const eligible = [];
  for (const name of [...packages].sort()) {
    const target = metadata.packages.find((item) => item.name === name && metadata.workspace_members.includes(item.id));
    if (!target) throw new Error(`Selected doctest package ${name} is missing from Cargo metadata; repair planner package ownership.`);
    if (target.targets.some((item) => item.doctest)) eligible.push(name);
  }
  if (!eligible.length) return null;
  return ["scripts/ci-run", "cargo", "test", "--locked", ...eligible.flatMap((name) => ["-p", name]), "--doc", "--", "--test-threads=1"];
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const metadata = spawnSync("cargo", ["metadata", "--locked", "--no-deps", "--format-version", "1"], { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  if (metadata.error) throw metadata.error;
  if (metadata.status !== 0) throw new Error(`Cargo metadata failed; repair manifests before selecting doctests. ${metadata.stderr}`);
  const args = doctestArguments(JSON.parse(process.env.RUST_TEST_MATRIX), JSON.parse(metadata.stdout));
  if (args) {
    const result = spawnSync("bash", args, { stdio: "inherit" });
    if (result.error) throw result.error;
    process.exitCode = result.status ?? 1;
  } else {
    console.log("Selected packages have no enabled library doctests; package tests still require a successful build.");
  }
}
