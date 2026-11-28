// Type-checks the TypeScript declarations against real outputs (#499):
// `tests/types/samples.ts` (written by the `typescript_samples` unit test
// from the wrapper's and the model's own outputs) against
// `figgy-types.d.ts`, and `tests/types/element.ts` against
// `figgy-chart.d.ts`, with `tsc --strict`.
//
// The compiler is `$TSC` when set, else TypeScript 5.6.3 from npm (`npx`).
//
//   node --test crates/web/tests/typescript.test.mjs
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const TYPES_DIR = path.join(path.dirname(fileURLToPath(import.meta.url)), "types");

function tsc(project) {
  const [command, ...args] = process.env.TSC
    ? [process.env.TSC]
    : ["npx", "--yes", "--package=typescript@5.6.3", "tsc"];
  const result = spawnSync(command, [...args, "-p", project], {
    encoding: "utf8",
    shell: process.platform === "win32",
  });
  if (result.error) throw result.error;
  return result;
}

test("the declarations type-check against real outputs and the element's use", () => {
  const result = tsc(path.join(TYPES_DIR, "tsconfig.json"));
  assert.equal(result.status, 0, `${result.stdout}${result.stderr}`);
});
