import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";

const runner = fileURLToPath(new URL("./run-nextest.sh", import.meta.url));
const testArgs = ["--profile", "ci", "--filterset", "not (binary(=toolchain_harness) & test(generated_toolchain_cases::))", "--partition", "count:2/3"];

function runSuite(args, status = 0) {
  const root = mkdtempSync(join(tmpdir(), "veln-nextest-scope-"));
  try {
    mkdirSync(join(root, "scripts"));
    writeFileSync(join(root, "scripts", "ci-run"), `printf '%s\\0' "$@"\nexit ${status}\n`);
    return spawnSync("bash", [runner, ...args], { cwd: root, encoding: "utf8" });
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

for (const [suite, packages, scope, buildArgs = []] of [
  ["package-veln-sema", "veln-sema", ["-p", "veln-sema"], ["--build-jobs", "1"]],
  ["group-sema-example", "veln-project veln-sema", ["-p", "veln-project", "-p", "veln-sema"], ["--build-jobs", "1"]],
  ["toolchain", "veln-cli", ["-p", "veln-cli", "--test", "toolchain_harness"]],
  ["repository-example", "veln-repo-fuzz veln-repo-workflow-scripts", ["-p", "veln-repo-fuzz", "-p", "veln-repo-workflow-scripts"]],
  ["group-foundation-example", "veln-ast veln-source", ["-p", "veln-ast", "-p", "veln-source"]],
]) {
  for (const [coverage, command] of [
    ["true", ["cargo", "llvm-cov", "--no-report", "nextest", ...buildArgs]],
    ["false", ["cargo", "nextest", "run", ...buildArgs]],
  ]) {
    test(`${suite} selects the ${coverage === "true" ? "coverage" : "plain"} nextest command and Cargo targets`, () => {
      const result = runSuite([suite, coverage, packages, ...testArgs]);
      assert.equal(result.status, 0, result.stderr);
      assert.deepEqual(result.stdout.split("\0").slice(0, -1), [
        ...(buildArgs.length ? ["--sema-nextest"] : []),
        ...command, "--locked", ...scope, "--no-tests", "pass", ...testArgs,
      ]);
    });
  }
}

test("rejects missing or unknown suites without falling back to a workspace build", () => {
  for (const args of [["", "false", "veln-cli"], ["typo", "false", "veln-cli"]]) {
    const result = runSuite(args);
    assert.equal(result.status, 64);
    assert.equal(result.stdout, "");
    assert.match(result.stderr, /Select package-<name>, group-<name>, toolchain, or repository/);
  }
});

test("rejects a missing or unknown coverage mode", () => {
  for (const args of [["package-veln-sema", "", "veln-sema"], ["package-veln-sema", "typo", "veln-sema", ...testArgs]]) {
    const result = runSuite(args);
    assert.equal(result.status, 64);
    assert.equal(result.stdout, "");
    assert.match(result.stderr, /Select true .* or false/);
  }
});

test("propagates test failures to the job", () => {
  const result = runSuite(["toolchain", "false", "veln-cli", ...testArgs], 42);
  assert.equal(result.status, 42);
});


test("rejects missing, wildcard and option-like package scopes before invoking Cargo", () => {
  for (const packages of ["", "veln-*", "--workspace", "veln-cli\nveln-sema"]) {
    const result = runSuite(["toolchain", "false", packages]);
    assert.equal(result.status, 64, packages);
    assert.equal(result.stdout, "", packages);
    assert.match(result.stderr, /exact Cargo package names/, packages);
  }
});

test("rejects scopes that do not match the suite identity", () => {
  for (const [suite, packages] of [["package-veln-sema", "veln-cli"], ["package-veln-sema", "veln-sema veln-cli"], ["toolchain", "veln-sema"], ["repository-example", "veln-cli"]]) {
    const result = runSuite([suite, "false", packages]);
    assert.equal(result.status, 64, `${suite}: ${packages}`);
    assert.equal(result.stdout, "");
  }
});
