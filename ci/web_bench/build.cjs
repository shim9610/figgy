// Build the web package of one or more git revisions for the bench pages.
//
//   node ci/web_bench/build.cjs before=<rev> after=HEAD [--features a,b]
//
// Each `name=rev` is checked out as a worktree under
// target/web-bench/src/<name> (HEAD and "." use the working tree itself),
// built for wasm32 in release with its own target directory, bound with
// wasm-bindgen --target web, and placed with its figgy-chart.js under
// target/web-bench/v/<name>/, where the pages load it. Needs the
// wasm32-unknown-unknown target and the wasm-bindgen CLI of Cargo.lock.
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../..");
const out = path.join(root, "target", "web-bench");
const args = process.argv.slice(2);
let features = "";
const variants = [];
for (let i = 0; i < args.length; i++) {
  if (args[i] === "--features") features = args[++i];
  else variants.push(args[i]);
}
if (!variants.length) {
  console.error("usage: node ci/web_bench/build.cjs name=rev [name=rev ...] [--features a,b]");
  process.exit(2);
}
const run = (cmd, argv, opts = {}) => {
  console.error(`$ ${cmd} ${argv.join(" ")}`);
  execFileSync(cmd, argv, { stdio: "inherit", ...opts });
};
for (const spec of variants) {
  const [name, rev] = spec.split("=");
  if (!name || !rev) throw Error(`bad variant '${spec}': use name=rev`);
  let tree = root;
  if (rev !== "HEAD" && rev !== ".") {
    tree = path.join(out, "src", name);
    if (fs.existsSync(tree)) run("git", ["worktree", "remove", "--force", tree], { cwd: root });
    run("git", ["worktree", "add", "--detach", tree, rev], { cwd: root });
  }
  const target = path.join(out, "target", name);
  const cargoArgs = ["build", "--release", "-p", "figgy", "--target", "wasm32-unknown-unknown"];
  if (features) cargoArgs.push("--features", features);
  run("cargo", cargoArgs, { cwd: tree, env: { ...process.env, CARGO_TARGET_DIR: target } });
  const dest = path.join(out, "v", name);
  fs.rmSync(dest, { recursive: true, force: true });
  fs.mkdirSync(dest, { recursive: true });
  run("wasm-bindgen", [
    "--target", "web", "--out-dir", path.join(dest, "pkg"), "--out-name", "figgy",
    path.join(target, "wasm32-unknown-unknown", "release", "figgy.wasm"),
  ]);
  fs.copyFileSync(path.join(tree, "crates", "web", "figgy-chart.js"), path.join(dest, "figgy-chart.js"));
  const rev_id = execFileSync("git", ["rev-parse", "HEAD"], { cwd: tree }).toString().trim();
  const dirty = tree === root
    && execFileSync("git", ["status", "--porcelain", "--", "crates"], { cwd: root }).toString().trim() !== "";
  fs.writeFileSync(path.join(dest, "build.json"), JSON.stringify({ name, rev: rev_id, dirty, features }, null, 2));
  console.error(`built ${name} (${rev_id.slice(0, 10)}${dirty ? ", with local changes" : ""})`);
}
