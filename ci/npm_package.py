#!/usr/bin/env python3
"""Assemble the `figgyplot` npm package from crates/web (#57).

The package is the browser product of crates/web under the npm name
`figgyplot`; the Cargo package, the generated file names and the API keep
their names. Its manifest is crates/web/npm/package.json.

Layout of the package directory:

    figgy-chart.js, figgy-chart.d.ts, figgy-types.d.ts   the default build
    pkg/figgy.js, pkg/figgy_bg.wasm, pkg/*.d.ts            its wasm-pack output
    full/  the same files for the build with the `map` and `bio` features

`figgy-chart.js` loads `./pkg/figgy.js`, which loads its wasm through
`new URL("figgy_bg.wasm", import.meta.url)`, so each copy finds its own
build once installed. `import "figgyplot"` is the default build and
`import "figgyplot/full"` the full one; `--no-full` leaves the second out.

Nothing is published: `--pack` runs `npm pack` and stops there.

    python3 ci/npm_package.py --pack
    python3 ci/npm_package.py --default-pkg crates/web/pkg --no-full --pack
"""
import argparse
import copy
import gzip
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / "crates" / "web"
MANIFEST = WEB / "npm" / "package.json"
README = WEB / "npm" / "README.md"
WASM_PACK = "wasm-pack@0.15.0"
FULL_FEATURES = "map,bio"
# The files `figgy-chart.js` needs beside it.
CHART_FILES = ("figgy-chart.js", "figgy-chart.d.ts", "figgy-types.d.ts")
# `LICENSE` carries the code licences and the notices of the fonts the wasm
# embeds; the two others are the code licences on their own.
LICENSES = ("LICENSE", "LICENSE-MIT", "LICENSE-APACHE")
# wasm-pack writes a manifest, a README and licences of its own into its
# output directory; the package has one of each at its root instead.
PKG_SKIP = {"package.json", "README.md", "LICENSE", "LICENSE-MIT", "LICENSE-APACHE", ".gitignore"}


def cargo_version(path):
    """The `[package]` version of a Cargo.toml."""
    in_package = False
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            in_package = stripped == "[package]"
        elif in_package:
            match = re.match(r'version\s*=\s*"([^"]+)"', stripped)
            if match:
                return match.group(1)
    raise RuntimeError(f"{path}: no [package] version")


def dist_tag(version):
    """The npm dist-tag a version goes out under: the word of its
    prerelease (`0.20.0-beta.1` -> `beta`), or `latest` for a release."""
    if "-" not in version:
        return "latest"
    return re.match(r"[A-Za-z]+", version.split("-", 1)[1]).group(0)


def check_manifest(manifest, product_version):
    """Refuse a manifest whose version or dist-tag does not match the
    product version, so a prerelease never becomes `latest` by mistake."""
    if manifest["name"] != "figgyplot":
        raise RuntimeError(f"package name is {manifest['name']!r}, expected 'figgyplot'")
    if manifest["version"] != product_version:
        raise RuntimeError(
            f"package version {manifest['version']} differs from the renderer's {product_version}")
    tag = manifest.get("publishConfig", {}).get("tag", "latest")
    if tag != dist_tag(manifest["version"]):
        raise RuntimeError(
            f"publishConfig.tag is {tag!r}; version {manifest['version']} goes out as "
            f"{dist_tag(manifest['version'])!r}")


def without_full(manifest):
    """The manifest of a package that has no `full/` build."""
    manifest = copy.deepcopy(manifest)
    del manifest["exports"]["./full"]
    manifest["files"] = [f for f in manifest["files"] if f != "full/"]
    return manifest


def copy_build(pkg, target):
    """Copy one build: the chart module beside its wasm-pack output."""
    pkg = Path(pkg)
    for name in ("figgy.js", "figgy_bg.wasm", "figgy.d.ts"):
        if not (pkg / name).is_file():
            raise RuntimeError(f"{pkg}: no {name}; is it wasm-pack's --target web output?")
    target.mkdir(parents=True)
    for name in CHART_FILES:
        shutil.copy2(WEB / name, target / name)
    out = target / "pkg"
    out.mkdir()
    for entry in sorted(pkg.iterdir()):
        if entry.name in PKG_SKIP:
            continue
        if entry.is_dir():
            shutil.copytree(entry, out / entry.name)
        else:
            shutil.copy2(entry, out / entry.name)


def assemble(out, default_pkg, full_pkg):
    """Write the package directory `out` and return its manifest."""
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    check_manifest(manifest, cargo_version(ROOT / "crates" / "renderer" / "Cargo.toml"))
    if full_pkg is None:
        manifest = without_full(manifest)
    if out.exists():
        shutil.rmtree(out)
    copy_build(default_pkg, out)
    if full_pkg is not None:
        copy_build(full_pkg, out / "full")
    shutil.copy2(README, out / "README.md")
    for name in LICENSES:
        shutil.copy2(WEB / name, out / name)
    (out / "package.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest


def tool(name):
    """The path of an npm command: on Windows `npx` and `npm` are `.cmd`
    files, which a process without a shell finds only by their full path."""
    path = shutil.which(name)
    if path is None:
        raise RuntimeError(f"{name} not found; install Node.js")
    return path


def build(target, features):
    """Run wasm-pack for crates/web into `target`. Options go before the
    crate path; what follows it goes to `cargo build`."""
    command = [tool("npx"), "--yes", WASM_PACK, "build", "--release", "--target", "web",
               "--out-dir", str(target), str(WEB), "--locked"]
    if features:
        command += ["--features", features]
    subprocess.run(command, check=True, cwd=ROOT)
    return target


def headline(manifest, package):
    """The first line of the report; a release may leave publishConfig out."""
    tag = manifest.get("publishConfig", {}).get("tag", "latest")
    return f"{manifest['name']}@{manifest['version']} (dist-tag {tag}) in {package}"


def sizes(out):
    """Raw and gzip sizes of each build's wasm."""
    rows = []
    for wasm in sorted(out.rglob("figgy_bg.wasm")):
        data = wasm.read_bytes()
        rows.append((str(wasm.relative_to(out)), len(data), len(gzip.compress(data, 9))))
    return rows


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--out", type=Path, default=ROOT / "target" / "npm",
                        help="working directory (default: target/npm)")
    parser.add_argument("--default-pkg", type=Path,
                        help="an existing wasm-pack output of the default build")
    parser.add_argument("--full-pkg", type=Path,
                        help="an existing wasm-pack output of the map+bio build")
    parser.add_argument("--no-full", action="store_true",
                        help="leave the full build out of the package")
    parser.add_argument("--pack", action="store_true", help="run npm pack on the result")
    args = parser.parse_args(argv)

    out = args.out.resolve()
    default_pkg = args.default_pkg or build(out / "build" / "default", None)
    full_pkg = None
    if not args.no_full:
        full_pkg = args.full_pkg or build(out / "build" / "full", FULL_FEATURES)
    package = out / "figgyplot"
    manifest = assemble(package, default_pkg, full_pkg)
    print(headline(manifest, package))
    for name, raw, packed in sizes(package):
        print(f"  {name}: {raw:,} bytes, {packed:,} gzip -9")
    if args.pack:
        result = subprocess.run([tool("npm"), "pack", "--json", "--pack-destination", str(out)],
                                cwd=package, check=True, capture_output=True, text=True)
        info = json.loads(result.stdout)[0]
        print(f"  {info['filename']}: {info['size']:,} bytes packed, "
              f"{info['unpackedSize']:,} unpacked, {info['entryCount']} files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
