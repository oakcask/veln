import { fileURLToPath } from "node:url";
import { resolve } from "node:path";

export function checkRustTestResults({ PLAN_RESULT, TEST_RESULT, DOC_RESULT, HAS_TESTS }) {
  if (PLAN_RESULT !== "success") throw new Error("Rust test planning did not succeed; repair the planner before accepting test results.");
  const expected = HAS_TESTS === "true" ? "success" : HAS_TESTS === "false" ? "skipped" : null;
  if (!expected || TEST_RESULT !== expected || DOC_RESULT !== expected) {
    throw new Error(`Selected Rust tests or doctests did not complete: tests=${TEST_RESULT}, doctests=${DOC_RESULT}, has_tests=${HAS_TESTS}. Resolve failed or cancelled jobs before merging.`);
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  checkRustTestResults(process.env);
}
