// Fetch the comparison libraries from npm into target/web-bench/lib, for
// the plotly and chartgpu pages.
//
//   node ci/web_bench/fetch_libs.cjs [plotly.js-dist-min@x] [chartgpu@y]
//
// Without versions it takes each package's latest release and records the
// versions in target/web-bench/lib/versions.json, which run.cjs prints.
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const root = path.resolve(__dirname, "../..");
const lib = path.join(root, "target", "web-bench", "lib");
const wanted = { plotly: "plotly.js-dist-min", chartgpu: "chartgpu" };
for (const spec of process.argv.slice(2)) {
  const name = spec.replace(/@[^@]*$/, "");
  const key = Object.keys(wanted).find((k) => wanted[k] === name);
  if (!key) throw Error(`unknown package '${spec}'`);
  wanted[key] = spec;
}
const npm = process.platform === "win32" ? "npm.cmd" : "npm";
const versions = {};
for (const [key, spec] of Object.entries(wanted)) {
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "web-bench-"));
  const out = execFileSync(npm, ["pack", spec, "--json"], { cwd: scratch, shell: process.platform === "win32" }).toString();
  const [{ filename, version, name }] = JSON.parse(out);
  const dest = path.join(lib, key);
  fs.rmSync(dest, { recursive: true, force: true });
  fs.mkdirSync(dest, { recursive: true });
  execFileSync("tar", ["xzf", path.join(scratch, filename), "-C", dest, "--strip-components=1"]);
  versions[key] = `${name}@${version}`;
  console.error(`${key}: ${name}@${version}`);
}
fs.writeFileSync(path.join(lib, "versions.json"), JSON.stringify(versions, null, 2));
