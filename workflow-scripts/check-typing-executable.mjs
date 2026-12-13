import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const model = "docs/specification/typing/typing-executable.pl";
const tests = "docs/specification/typing/typing-rules-export-tests.pl";

// Use the actual projection, not an approximation of the Prolog syntax.
export function checkRuleLinks(projection, pages, modelText) {
  const ids = new Set(Array.from(projection.matchAll(/^## ([a-z][a-z0-9_]*)$/gm), m => m[1]));
  if (!ids.size) throw new Error("Restore rule ID headings in the typing projection to check prose links.");
  const gaps = new Map();
  for (const [, page, section, reason] of modelText.matchAll(/^\| (types|effects) \| ([^|\n]+) \| ([^|\n]+) \|$/gm)) {
    const key = `${page}: ${section}`;
    if (gaps.has(key) || !reason.trim()) throw new Error(`Give ${key} one reason in Prose coverage to explain the unmodeled boundary.`);
    gaps.set(key, reason);
  }
  const report = [];
  for (const [page, text] of Object.entries(pages)) {
    const prose = text.replace(/^```[^\n]*\n[\s\S]*?^```[ \t]*$/gm, "");
    const headings = [...prose.matchAll(/^#{2,3} (.+)$/gm)];
    if (!headings.length) throw new Error(`Restore ${page} section headings to check rule coverage.`);
    headings.forEach(([heading, title], i) => {
      const key = `${page}: ${title}`;
      const body = prose.slice(headings[i].index + heading.length, headings[i + 1]?.index);
      let linked = false;
      for (const [, label] of body.matchAll(/\[([^\]]*)\]\(typing\/README\.md#[^)]+\)/g)) {
        const names = [...label.matchAll(/`([^`]+)`/g)];
        if (!names.length) throw new Error(`Name the projected rule IDs in backticks in the ${key} link to identify its judgment.`);
        for (const [, id] of names) {
          if (!ids.has(id)) throw new Error(`Unknown rule ${id} in ${key}. Update the link to match the generated typing rule view.`);
        }
        linked = true;
      }
      if (!linked) {
        if (!gaps.has(key)) throw new Error(`Link ${key} to a typing rule or explain the gap in Prose coverage so unmodeled sections stay visible.`);
        report.push(`${key} — ${gaps.get(key)}`);
        gaps.delete(key);
      }
    });
  }
  if (gaps.size) throw new Error(`Remove stale Prose coverage entries for linked or removed sections: ${[...gaps.keys()].join(", ")}.`);
  return report;
}

function publishProjection(projection) {
  const read = name => readFileSync(resolve(root, "docs/specification", `${name}.md`), "utf8");
  const gaps = checkRuleLinks(projection, { types: read("types"), effects: read("effects") }, read("typing/README"));
  console.log(`Sections without rule links (${gaps.length}):`);
  for (const gap of gaps) console.log(`- ${gap}`);
  process.stdout.write(projection);
}

export function checkTyping(run = spawnSync, publish = publishProjection) {
  for (const [stage, ...args] of [
    ["Fixture check", model, "--", "--check"],
    ["Rule projection tests", tests, "-g", "run_tests", "-t", "halt"],
    ["Comparison and divergence tests", "docs/specification/typing/typing-comparison-tests.pl", "-g", "run_tests", "-t", "halt"],
    ["Markdown generation", model, "--", "--rules"],
  ]) {
    const projecting = args.includes("--rules");
    const { error, status, stdout } = run("swipl", ["-q", "--on-error=halt", "-f", "none", "-s", ...args], {
      cwd: root,
      timeout: 30_000,
      encoding: "utf8",
      stdio: projecting ? ["ignore", "pipe", "inherit"] : "inherit",
    });
    if (error?.code === "ENOENT") {
      throw new Error("Install SWI-Prolog (swipl) to check the executable typing rules.");
    }
    if (error || status !== 0) {
      const reason = error ? `: ${error.message}` : "";
      throw new Error(`${stage} failed${reason}. Compare the reported rule or fixture with Compatibility and limits in docs/specification/types.md. Fix the model, fixture or projection so the executable and readable rules agree.`);
    }
    if (projecting) {
      publish(stdout);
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
