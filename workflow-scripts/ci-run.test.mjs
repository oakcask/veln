import assert from "node:assert/strict";
import { copyFileSync, mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
import test from "node:test";

const repositoryRoot = join(dirname(fileURLToPath(import.meta.url)), "..");

function runCiCommand(args, extraEnvironment = {}) {
  const root = mkdtempSync(join(tmpdir(), "veln-ci-run-"));
  const scripts = join(root, "scripts");
  mkdirSync(scripts);
  copyFileSync(join(repositoryRoot, "scripts", "ci-run"), join(scripts, "ci-run"));
  writeFileSync(
    join(scripts, "agent-run"),
    `set -eu
printf '%s\n' "${"${CARGO_BUILD_JOBS-unset}"}"
printf '%s\n' "${"${CARGO_INCREMENTAL-unset}"}"
printf '%s\n' "${"${VELN_AGENT_TIMEOUT:?}"}"
printf '%s\n' "${"${VELN_AGENT_MEMORY_MB:?}"}"
printf '%s\n' "${"${VELN_AGENT_JAVA_OPTIONS:?}"}"
printf '<%s>' "$@"
printf '\n'
exit "${"${CI_RUN_TEST_EXIT:-0}"}"
`,
  );

  try {
    return spawnSync("bash", ["scripts/ci-run", ...args], {
      cwd: root,
      encoding: "utf8",
      env: { ...process.env, ...extraEnvironment },
    });
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

for (const jobs of [undefined, "", "99"]) {
  test(`bounds Cargo concurrency with inherited jobs ${JSON.stringify(jobs)}`, () => {
    const result = runCiCommand(["cargo", "test", "--workspace"], {
      CARGO_BUILD_JOBS: jobs,
      CARGO_INCREMENTAL: "1",
      VELN_AGENT_TIMEOUT: "99h",
      VELN_AGENT_JAVA_OPTIONS: "-Xmx99g",
      VELN_AGENT_MEMORY_MB: "99999",
    });

    assert.equal(result.status, 0);
    assert.equal(
      result.stdout,
      "2\n1\n540s\n4096\n-XX:+PerfDisableSharedMem -Xmx256m -XX:ActiveProcessorCount=2\n<cargo><test><--workspace>\n",
    );
  });
}

test("leaves more time for serial semantic builds without lifting the memory cap", () => {
  const result = runCiCommand(["--sema-nextest", "cargo", "nextest", "run", "-p", "veln-sema"], {
    VELN_AGENT_TIMEOUT: "99h",
    VELN_AGENT_MEMORY_MB: "99999",
  });

  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(result.stdout.split("\n").slice(2, 4), ["660s", "4096"]);
  assert.ok(result.stdout.endsWith("<cargo><nextest><run><-p><veln-sema>\n"));
});

test("preserves literal arguments and the guarded command's exit status", () => {
  const result = runCiCommand(["probe", "two words", "*", "--literal"], {
    CI_RUN_TEST_EXIT: "23",
  });

  assert.equal(result.status, 23);
  assert.ok(result.stdout.endsWith("<probe><two words><*><--literal>\n"));
});

test("rejects a missing command", () => {
  for (const args of [[], ["--sema-nextest"]]) {
    const result = runCiCommand(args);

    assert.equal(result.status, 64);
    assert.equal(result.stdout, "");
    assert.match(result.stderr, /usage: bash scripts\/ci-run/);
  }
});
