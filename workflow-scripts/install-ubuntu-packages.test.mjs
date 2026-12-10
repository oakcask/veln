import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";
import { fallbackSources, installUbuntuPackages } from "./install-ubuntu-packages.mjs";

function fixture({ origins = "Ubuntu\nMicrosoft\n", failAt } = {}) {
  const calls = [];
  let sourcePath;
  let sources;
  const failure = new Error("APT failed");
  const run = (command, args) => {
    calls.push([command, ...args]);
    const sourceOption = args.find((arg) => arg.startsWith("Dir::Etc::sourcelist="));
    if (sourceOption) {
      sourcePath = sourceOption.slice("Dir::Etc::sourcelist=".length);
      sources = readFileSync(sourcePath, "utf8");
    }
    if (calls.length === failAt) throw failure;
    if (command === "apt-get") return origins;
    if (command === "dpkg") return "amd64\n";
    return "";
  };
  return {
    calls, failure,
    get sourcePath() { return sourcePath; },
    get sources() { return sources; },
    install: () => installUbuntuPackages(["swi-prolog-nox"], {
      run, readRelease: () => 'ID=ubuntu\nVERSION_CODENAME=resolute\n', log: () => {},
    }),
  };
}

test("uses configured repositories when an Ubuntu index is available", () => {
  const state = fixture();
  state.install();
  assert.deepEqual(state.calls, [
    ["sudo", "apt-get", "update"],
    ["apt-get", "indextargets", "--format", "$(ORIGIN)"],
    ["sudo", "apt-get", "install", "--yes", "--no-install-recommends", "swi-prolog-nox"],
  ]);
  assert.equal(state.sourcePath, undefined);
});

for (const origins of ["Microsoft\n", ""]) {
  test(`recovers missing Ubuntu indexes (${origins ? "third-party only" : "empty"}) without changing global sources`, () => {
    const state = fixture({ origins });
    state.install();
    assert.match(state.sources, /Suites: resolute resolute-updates resolute-security\n/);
    assert.match(state.sources, /Components: .*universe/);
    assert.match(state.sources, /Signed-By: .*ubuntu-archive-keyring.gpg/);
    const options = ["-o", `Dir::Etc::sourcelist=${state.sourcePath}`, "-o", "Dir::Etc::sourceparts=-"];
    assert.deepEqual(state.calls.slice(3), [
      ["sudo", "apt-get", ...options, "update"],
      ["sudo", "apt-get", ...options, "install", "--yes", "--no-install-recommends", "swi-prolog-nox"],
    ]);
    assert.equal(existsSync(state.sourcePath), false);
  });
}

for (const failAt of [1, 2, 3]) {
  test(`propagates normal APT failure at command ${failAt} without masking it with a fallback`, () => {
    const state = fixture({ failAt });
    assert.throws(state.install, (error) => error === state.failure);
    assert.equal(state.calls.length, failAt);
    assert.equal(state.sourcePath, undefined);
  });
}

for (const failAt of [4, 5]) {
  test(`cleans up temporary sources after fallback ${failAt === 4 ? "update" : "install"} failure`, () => {
    const state = fixture({ origins: "Microsoft\n", failAt });
    assert.throws(state.install, (error) => error === state.failure);
    assert.equal(state.calls.length, failAt);
    assert.equal(existsSync(state.sourcePath), false);
  });
}

test("uses the runner release and rejects unsupported or invalid fallback configurations", () => {
  assert.match(fallbackSources('ID=ubuntu\nVERSION_CODENAME="noble"\n', "amd64"), /Suites: noble noble-updates noble-security/);
  for (const [release, architecture] of [
    ["ID=debian\nVERSION_CODENAME=trixie", "amd64"],
    ["ID=ubuntu", "amd64"],
    ["ID=ubuntu\nVERSION_CODENAME=resolute\n", "arm64"],
    ["ID=ubuntu\nVERSION_CODENAME=resolute injected", "amd64"],
  ]) {
    assert.throws(() => fallbackSources(release, architecture), /configure official package sources/);
  }
});

test("rejects empty package lists and APT options before executing commands", () => {
  for (const packages of [[], ["--allow-unauthenticated"]]) {
    assert.throws(() => installUbuntuPackages(packages, { run: () => assert.fail("must not run") }), /Pass Ubuntu package names/);
  }
});
