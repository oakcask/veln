import assert from "node:assert/strict";
import test from "node:test";
import { checkTyping } from "./check-typing-executable.mjs";

test("the typing check bounds fixtures, projection tests and Markdown generation", () => {
  const calls = [];
  checkTyping((command, args, options) => {
    assert.equal(command, "swipl");
    assert.ok(options.timeout > 0);
    calls.push(args);
    return { status: 0 };
  });
  assert.ok(calls.some((args) => args.includes("--check")));
  assert.ok(calls.some((args) => args.includes("run_tests")));
  assert.ok(calls.some((args) => args.includes("docs/specification/typing/typing-comparison-tests.pl")));
  assert.ok(calls.some((args) => args.includes("--rules")));
});

test("a failed projection test stops generation and names the typing authority", () => {
  const calls = [];
  assert.throws(() => checkTyping((_, args) => {
    calls.push(args);
    return { status: args.includes("run_tests") ? 1 : 0 };
  }), /projection tests.*types\.md/i);
  assert.ok(!calls.some((args) => args.includes("--rules")));
});

test("missing Prolog and timeouts are not reported as typing rejections", () => {
  assert.throws(() => checkTyping(() => ({ error: { code: "ENOENT" } })), /install SWI-Prolog/i);
  assert.throws(() => checkTyping(() => ({ error: new Error("timeout") })), /Fixture check.*timeout/);
});
