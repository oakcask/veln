import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

function runCommand(command, args, capture = false) {
  const result = spawnSync(command, args, {
    encoding: "utf8",
    stdio: capture ? ["ignore", "pipe", "inherit"] : "inherit",
  });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    const error = new Error(`${command} ${args[0]} failed; inspect the APT output and repair the runner's package sources before retrying dependency setup.`);
    error.exitCode = result.status ?? 1;
    throw error;
  }
  return result.stdout ?? "";
}

export function fallbackSources(osRelease, architecture) {
  const fields = Object.fromEntries(osRelease.split("\n").filter((line) => line.includes("=")).map((line) => {
    const separator = line.indexOf("=");
    return [line.slice(0, separator), line.slice(separator + 1).replace(/^"(.*)"$/, "$1")];
  }));
  if (fields.ID !== "ubuntu" || !/^[a-z]+$/.test(fields.VERSION_CODENAME ?? "") || architecture.trim() !== "amd64") {
    throw new Error("The APT fallback requires an Ubuntu amd64 runner with VERSION_CODENAME; configure official package sources for this runner before retrying.");
  }
  const codename = fields.VERSION_CODENAME;
  return `Types: deb\nURIs: https://archive.ubuntu.com/ubuntu\nSuites: ${codename} ${codename}-updates ${codename}-security\nComponents: main restricted universe multiverse\nSigned-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg\n`;
}

export function installUbuntuPackages(packages, {
  run = runCommand,
  readRelease = () => readFileSync("/etc/os-release", "utf8"),
  log = console.log,
} = {}) {
  if (packages.length === 0 || packages.some((name) => !/^[a-z0-9][a-z0-9+.-]*$/.test(name))) {
    throw new Error("Pass Ubuntu package names to install so dependency setup has explicit inputs.");
  }
  run("sudo", ["apt-get", "update"]);
  const origins = run("apt-get", ["indextargets", "--format", "$(ORIGIN)"], true);
  if (origins.split("\n").some((origin) => origin.trim() === "Ubuntu")) {
    run("sudo", ["apt-get", "install", "--yes", "--no-install-recommends", ...packages]);
    return;
  }

  log("APT has no Ubuntu index; retrying dependency setup against the signed official archive for this runner's release.");
  const sources = fallbackSources(readRelease(), run("dpkg", ["--print-architecture"], true));
  const directory = mkdtempSync(join(tmpdir(), "veln-apt-"));
  try {
    const sourcePath = join(directory, "ubuntu.sources");
    writeFileSync(sourcePath, sources);
    // Scope the fallback to these commands; preserve the runner's source files.
    const options = ["-o", `Dir::Etc::sourcelist=${sourcePath}`, "-o", "Dir::Etc::sourceparts=-"];
    run("sudo", ["apt-get", ...options, "update"]);
    run("sudo", ["apt-get", ...options, "install", "--yes", "--no-install-recommends", ...packages]);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    installUbuntuPackages(process.argv.slice(2));
  } catch (error) {
    console.error(error.message);
    process.exitCode = error.exitCode ?? 1;
  }
}
