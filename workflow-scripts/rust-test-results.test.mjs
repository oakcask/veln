import assert from "node:assert/strict";
import test from "node:test";
import { checkRustTestResults } from "./check-rust-test-results.mjs";
import { doctestArguments } from "./run-rust-doctests.mjs";

test("aggregate check requires all selected jobs and accepts only an explicitly empty selection", () => {
  for (const [hasTests, testResult, docResult, accepted] of [
    ["true", "success", "success", true], ["false", "skipped", "skipped", true],
    ["true", "failure", "success", false], ["true", "cancelled", "success", false],
    ["true", "success", "failure", false], ["true", "skipped", "skipped", false],
    ["false", "success", "skipped", false], ["", "skipped", "skipped", false],
  ]) {
    const run = () => checkRustTestResults({ PLAN_RESULT: "success", HAS_TESTS: hasTests, TEST_RESULT: testResult, DOC_RESULT: docResult });
    if (accepted) assert.doesNotThrow(run);
    else assert.throws(run, /Resolve failed or cancelled jobs/);
  }
  assert.throws(() => checkRustTestResults({ PLAN_RESULT: "failure", HAS_TESTS: "false", TEST_RESULT: "skipped", DOC_RESULT: "skipped" }), /repair the planner/);
});

test("doctests deduplicate selected packages across toolchain partitions without a workspace build", () => {
  const metadata = {
    workspace_members: ["veln-cli", "veln-sema", "veln-repo-fuzz", "veln-repo-workflow-scripts"],
    packages: ["veln-cli", "veln-sema", "veln-repo-fuzz", "veln-repo-workflow-scripts"].map((name) => ({ name, id: name, targets: [{ doctest: name !== "veln-cli" && name !== "veln-repo-fuzz" }] })),
  };
  assert.deepEqual(doctestArguments({ include: [
    { packages: "veln-sema" }, { packages: "veln-cli" }, { packages: "veln-cli" },
    { packages: "veln-repo-fuzz veln-repo-workflow-scripts" },
  ] }, metadata), ["scripts/ci-run", "cargo", "test", "--locked", "-p", "veln-repo-workflow-scripts", "-p", "veln-sema", "--doc", "--", "--test-threads=1"]);
  for (const matrix of [{}, { include: [] }, { include: [{ packages: "--workspace" }] }, { include: [{ packages: "veln-*" }] }]) {
    assert.throws(() => doctestArguments(matrix, metadata));
  }
  assert.equal(doctestArguments({ include: [{ packages: "veln-cli veln-repo-fuzz" }] }, metadata), null);
  assert.throws(() => doctestArguments({ include: [{ packages: "unknown-package" }] }, metadata), /missing from Cargo metadata/);
});
