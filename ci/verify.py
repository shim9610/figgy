#!/usr/bin/env python3
"""Validate sources or extracted registry packages; never upload packages."""
import argparse
import fnmatch
import hashlib
import json
import os
import re
from pathlib import Path, PurePosixPath
import shlex
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from package_docs import audit_document_links, check_checkout

ROOT = Path(__file__).resolve().parents[1]
PACKAGES = ("figgy-model", "figgy-renderer")
# The package tests split across CI jobs that run at once (#584). A named
# shard runs only its integration test binaries; `main` runs every other
# integration test, the doctests and the GPU numeric and missing-GPU checks;
# `lib` and `lib-rest` split the library tests between them; `all` runs
# everything in one job. Each runner has its own layout (`LAYOUTS`), split
# only where a job was long there.
#
# The five slowest integration test binaries. Every layout's named shards
# own exactly these, and the repository job's `heavy` shard runs them.
HEAVY = ("decoration_oracle", "pick_draw_agreement", "shader_set_scenes",
         "theme_matrix", "vector_export")
# The named shards of each layout and their binaries, keyed by the runner's
# `runner.os`. A layout with `picks-rest` splits `pick_draw_agreement` by
# test name between `picks` and `picks-rest` (`FILTER_SPLITS`); one with
# `main-rest` splits the unowned binaries between `main` and `main-rest`
# (`main_shard`). On lavapipe no job reached 26 minutes unsplit. On Metal
# only `pick_draw_agreement` was long (57 minutes). On WARP
# `decoration_oracle` took 39 minutes, `theme_matrix` 31, `vector_export`
# 29, `pick_draw_agreement` 40 and the unowned binaries 47.
LAYOUTS = {
    "Linux": {
        "picks": ("pick_draw_agreement",),
        "decorations": ("decoration_oracle", "vector_export"),
        "scenes": ("theme_matrix", "shader_set_scenes"),
    },
    "macOS": {
        "picks": ("pick_draw_agreement",),
        "picks-rest": ("pick_draw_agreement",),
        "decorations": ("decoration_oracle", "vector_export"),
        "scenes": ("theme_matrix", "shader_set_scenes"),
    },
    "Windows": {
        "main-rest": (),
        "picks": ("pick_draw_agreement",),
        "picks-rest": ("pick_draw_agreement",),
        "decorations": ("decoration_oracle",),
        "vector-export": ("vector_export",),
        "scenes": ("theme_matrix",),
        "shader-scenes": ("shader_set_scenes",),
    },
}
# The library test modules the `lib` shard runs (libtest name filters,
# substrings of a test's path); `lib-rest` runs every other library test by
# skipping the same strings, so the two cover the library exactly once.
# `streaming_request_tests` is 58% of the library's time (666 of 1145 s on
# lavapipe), so it runs alone.
LIB_MODULES = ("renderer::streaming_request_tests::",)
LIB_SHARDS = ("lib", "lib-rest")
# The `pick_draw_agreement` tests the `picks` shard runs where the layout
# has `picks-rest`, which skips these strings, so a new or renamed test runs
# there. The five are 27.5 of the binary's 57.4 minutes on Metal and 17.8 of
# 39.5 on WARP.
PICK_TESTS = (
    "drawn_kinds_pick_where_they_paint_on_a_probability_axis",
    "area_fills_pick_where_they_paint",
    "stems_pick_where_they_paint",
    "error_bars_pick_where_their_stems_and_caps_are_drawn",
    "random_composite_markers_and_star_lines_pick_where_they_draw",
)
# A shard that runs only the tests matching its strings, and the shard that
# runs the same binaries with the same strings skipped. A pair is in force
# in the layouts that have both shards.
FILTER_SPLITS = {
    "lib": ("lib-rest", LIB_MODULES),
    "picks": ("picks-rest", PICK_TESTS),
}
# The shards that share the integration tests no named shard owns, each
# binary going to one of them by a hash of its name (`main_shard`), in the
# layouts that have `main-rest`.
MAIN_SHARDS = ("main", "main-rest")
# The shards that also run the doctests, the GPU numeric tests, the
# Dashboard Sans runs and the missing-GPU checks.
WHOLE_SHARDS = ("all", "main")


def layout_shards(layout):
    """The shards CI runs in `layout`, without `static`."""
    return ["main", *LIB_SHARDS, *LAYOUTS[layout]]


PACKAGE_SHARDS = ("all", *dict.fromkeys(shard for layout in LAYOUTS
                                        for shard in layout_shards(layout)))
# The repository job's shards (`repository_runs`): `lib` the library tests
# and every doctest, `heavy` the `HEAVY` binaries, `main`
# every other target; `all` is the unsharded `cargo test --workspace`.
REPOSITORY_SHARDS = ("all", "main", "lib", "heavy")
# The cargo-semver-checks release the `semver` stage runs (#584). CI installs
# this version (`SEMVER_CHECKS_VERSION` in the workflow).
SEMVER_CHECKS_VERSION = "0.52.0"
# The extracted workspace's profile: the root manifest's (see Cargo.toml),
# which `cargo package` does not carry.
TEST_PROFILE = (
    "[profile.test]\nopt-level = 1\n\n"
    "[profile.test.package.\"*\"]\nopt-level = 3\n"
)
RESULTS = ROOT / "target" / "ci-results"
LOG = None


def report(message):
    print(message, flush=True)
    if LOG is not None:
        LOG.write(message + "\n")
        LOG.flush()


def run(args, *, cwd=ROOT, env=None, capture=False, collect=False):
    """Run `args`; `capture` returns the output silently, `collect` streams
    it line by line (so a timeout does not hide it) and returns it too."""
    report(f"+ {shlex.join(map(str, args))}")
    if capture:
        return subprocess.run(args, cwd=cwd, env=env, check=True, text=True,
                              encoding="utf-8", stdout=subprocess.PIPE).stdout
    lines = []
    with subprocess.Popen(args, cwd=cwd, env=env, text=True, encoding="utf-8",
                          errors="replace", stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT) as process:
        for line in process.stdout:
            line = line.rstrip("\r\n")
            report(line)
            if collect:
                lines.append(line)
        if process.wait():
            raise subprocess.CalledProcessError(process.returncode, args)
    return "\n".join(lines) if collect else None


# Lints that keep product code free of panics and dropped errors (#152) and
# of locks (`disallowed_types`, CLAUDE.md rule 4). Only these run
# (`-A clippy::all` first). The assert family and the lock types are listed in
# the root `clippy.toml`; a derive's generated const
# checks and `const _: () = assert!(..)` fail the build and never run, so
# `panic_gate_findings` drops those.
# The series-kind features of the renderer (#620), each also a feature of
# the model and of the browser wrapper.
SERIES_KIND_FEATURES = ("feynman", "energy_levels", "monotonic", "bar", "field", "radial",
                        "three_d", "molecule", "vector", "errorbar", "parallel", "ternary", "streaming",
                        "genomic", "hierarchy", "tracks", "annotation-image", "polygon", "ribbon",
                        "map", "tile_matrix", "sequence", "network", "region_select", "bio",
                        "vector-text")
PANIC_GATE_LINTS = ("unwrap_used", "expect_used", "panic", "unreachable", "todo",
                    "unimplemented", "disallowed_macros", "let_underscore_must_use",
                    "let_underscore_future", "unused_result_ok", "disallowed_types")
PANIC_GATE_TARGETS = (
    ("--all-features",),
    ("--target", "wasm32-unknown-unknown", "--features", "figgy-renderer/serde"),
)


def call_site(span):
    """The span in figgy's source: a core macro's span resolved to its caller."""
    while span["file_name"].startswith("/rustc") and span.get("expansion"):
        span = span["expansion"]["span"]
    return span


def compile_time_assert(span, read=lambda name: Path(name).read_text().splitlines()):
    """A derive expansion or a `const _` item: a build-time check, not a panic path."""
    expansion = span.get("expansion")
    while expansion:
        if (expansion.get("macro_decl_name") or "").startswith("#[derive"):
            return True
        expansion = expansion["span"].get("expansion")
    site = call_site(span)
    try:
        lines = read(site["file_name"])
    except OSError:
        return False
    for index in range(site["line_start"] - 1, max(site["line_start"] - 5, -1), -1):
        text = lines[index].strip()
        if text.startswith("const _"):
            return True
        if index < site["line_start"] - 1 and text.endswith((";", "{", "}")):
            return False
    return False


def panic_gate_findings(messages, read=lambda name: Path(name).read_text().splitlines()):
    """`path:line lint` for every gate finding in cargo's JSON message stream."""
    found = set()
    for line in messages:
        try:
            message = json.loads(line)
        except ValueError:
            continue
        if message.get("reason") != "compiler-message":
            continue
        diagnostic = message["message"]
        code = (diagnostic.get("code") or {}).get("code") or ""
        if not code.startswith("clippy::"):
            continue
        for span in diagnostic["spans"]:
            if not span["is_primary"]:
                continue
            if code == "clippy::disallowed_macros" and compile_time_assert(span, read):
                continue
            site = call_site(span)
            found.add(f"{site['file_name']}:{site['line_start']} {code}")
    return sorted(found)


def standalone_crates(root=ROOT):
    """Crates with their own workspace and lockfile, outside the root
    workspace: `tools/playground`, `tools/loom-poller`, `examples/egui`
    (#459, #465). A root dependency bump does not refresh their lockfiles."""
    found = []
    for directory in ("tools", "examples"):
        for lock in sorted((root / directory).glob("*/Cargo.lock")):
            manifest = lock.with_name("Cargo.toml")
            if manifest.is_file() and "\n[workspace]" in "\n" + manifest.read_text(encoding="utf-8"):
                found.append(manifest)
    return found


# A file a packaged crate reads must ship in its package: the package tests
# build from the extracted `.crate`, which has no sibling crates (#842, #866).
INCLUDE_MACRO = re.compile(r'\binclude(?:_str|_bytes)?!\s*\(\s*(?:"((?:[^"\\]|\\.)*)"'
                           r'|concat!\s*\(\s*env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*\)((?:\s*,\s*"[^"]*")*)\s*\))')
PATH_ATTRIBUTE = re.compile(r'#\[\s*path\s*=\s*"([^"]*)"\s*\]')
MANIFEST_DIR = re.compile(r'env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*\)')
LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"')


def packaged_crate_directories(root=ROOT):
    """The directories of the crates `PACKAGES` names, by their manifests."""
    found = {}
    for manifest in sorted((root / "crates").glob("*/Cargo.toml")):
        name = tomllib.loads(manifest.read_text(encoding="utf-8")).get("package", {}).get("name")
        if name in PACKAGES:
            found[name] = manifest.parent
    return found


def packaged(relative, patterns):
    """Whether a crate-relative POSIX path matches the manifest's `include`
    patterns (rooted `/dir/**` and `/glob` forms, the ones the manifests use)."""
    for pattern in patterns:
        pattern = pattern.lstrip("/")
        if pattern.endswith("/**"):
            if relative.startswith(pattern[:-2]):
                return True
        elif "/" not in relative and fnmatch.fnmatchcase(relative, pattern):
            return True
    return False


def package_read_findings(crate):
    """Files the crate's Rust sources, tests and examples include or read
    that its package does not carry: `include!`, `include_str!`,
    `include_bytes!` and `#[path]` targets outside the package, and runtime
    paths built on `CARGO_MANIFEST_DIR` that leave the crate."""
    patterns = tomllib.loads((crate / "Cargo.toml").read_text(encoding="utf-8"))["package"].get("include", ["/**"])
    findings = []

    def check(source, line, target, runtime=False):
        resolved = Path(os.path.normpath(target))
        try:
            relative = resolved.relative_to(crate).as_posix()
        except ValueError:
            relative = None
        if relative is None or (not runtime and not packaged(relative, patterns)):
            findings.append(f"{source.relative_to(crate.parent.parent).as_posix()}:{line}: "
                            f"reads {Path(os.path.relpath(resolved, crate)).as_posix()}, which the package does not carry")

    for source in sorted(crate.rglob("*.rs")):
        relative_source = source.relative_to(crate).as_posix()
        if relative_source.startswith("target/") or not packaged(relative_source, patterns):
            continue
        text = source.read_text(encoding="utf-8")
        def line_of(offset):
            return text.count("\n", 0, offset) + 1
        for match in INCLUDE_MACRO.finditer(text):
            if match.group(1) is not None:
                check(source, line_of(match.start()), source.parent / match.group(1))
            else:
                parts = "".join(LITERAL.findall(match.group(2)))
                check(source, line_of(match.start()), crate / parts.lstrip("/"))
        for match in PATH_ATTRIBUTE.finditer(text):
            check(source, line_of(match.start()), source.parent / match.group(1))
        for match in MANIFEST_DIR.finditer(text):
            if text[max(0, match.start() - 40):match.start()].rstrip().endswith("concat!("):
                continue  # A compile-time include, checked above.
            statement = text[match.end():text.find(";", match.end()) % (len(text) + 1)]
            if re.search(r'\.(?:parent|ancestors)\s*\(', statement):
                findings.append(f"{source.relative_to(crate.parent.parent).as_posix()}:"
                                f"{line_of(match.start())}: leaves the crate through CARGO_MANIFEST_DIR")
            for literal in LITERAL.findall(statement):
                if ".." in PurePosixPath(literal).parts:
                    check(source, line_of(match.start()), crate / literal, runtime=True)
    return findings


def check_package_reads(root=ROOT):
    findings = [f for crate in packaged_crate_directories(root).values()
                for f in package_read_findings(crate)]
    if findings:
        raise RuntimeError("packaged crates read files their packages do not carry:\n"
                           + "\n".join(findings))


def static():
    # CI script and package-relative documentation checks run before any compilation.
    run([sys.executable, "-B", "-m", "unittest", "discover", "-s", "ci", "-p", "test_*.py"])
    check_checkout(ROOT)
    check_package_reads()
    # Formatting is also checked before any build.
    run(["cargo", "fmt", "--all", "--check"])
    # The standalone crates' lockfiles still resolve: a root dependency bump
    # that leaves one stale fails here, not in the master PR's repository
    # job (#458, #464, #465).
    for manifest in standalone_crates():
        run(["cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path",
             str(manifest)], capture=True)
    run(["cargo", "check", "--locked", "--workspace", "--all-targets"])
    run(["cargo", "check", "--locked", "--workspace", "--all-targets", "--all-features"])
    run(["cargo", "check", "--locked", "--workspace", "--target", "wasm32-unknown-unknown"])
    # No panic path and no dropped error in product code (#152), native and WASM.
    # `--cap-lints warn` keeps CI's `RUSTFLAGS=-D warnings` from turning the
    # findings into compile errors before the gate filters them: compile-time
    # `const _` assertions and derive expansions are exempt.
    lints = ["--cap-lints", "warn", "-A", "clippy::all",
             *(f for lint in PANIC_GATE_LINTS for f in ("-W", f"clippy::{lint}"))]
    findings = []
    for target in PANIC_GATE_TARGETS:
        output = run(["cargo", "clippy", "--locked", "--workspace", "--lib", "--bins", *target,
                      "--message-format=json", "--", *lints], capture=True)
        findings += panic_gate_findings(output.splitlines())
    if findings:
        raise RuntimeError("product code has panic paths, dropped errors (#152) or locks (rule 4):\n"
                           + "\n".join(sorted(set(findings))))
    # Host defaults are for hosts (#266): the model and renderer libraries
    # build without the `helpers` feature, so their own code cannot fall back
    # on `Default` or the `default` module. Native and WASM, with and without
    # serde (serde reads omitted fields through `crate::defaults`).
    for target in ([], ["--target", "wasm32-unknown-unknown"]):
        for features in ([], ["--features", "serde"]):
            run(["cargo", "check", "--locked", "-p", PACKAGES[0], "-p", PACKAGES[1], "--lib",
                 "--no-default-features", *features, *target])
    # Their unit tests too: inside the crates a test reads `crate::defaults`
    # like product code, never `Default` (#266). The tests need serde; the
    # renderer's also need the CPU twins.
    # The renderer's unit tests draw with the bundled fonts, so they keep
    # `bundled-fonts` on.
    run(["cargo", "check", "--locked", "-p", PACKAGES[0], "-p", PACKAGES[1], "--lib",
         "--profile", "test", "--no-default-features", "--features",
         f"{PACKAGES[0]}/serde,{PACKAGES[1]}/serde,{PACKAGES[1]}/test-internals,"
         f"{PACKAGES[1]}/bundled-fonts"])
    # The bundled fonts are additive Cargo features (#525): the renderer
    # library builds with none, with each alone and with all of them (the
    # default, checked above). Without fonts, text no face can draw fails
    # with `FiggyError::NoFont`; that test draws on the CPU only.
    # Figgy Dashboard Sans (#527) is optional and off by default, outside
    # `bundled-fonts`: the library builds with it alone and beside the
    # defaults, the renderer's unit tests with it on, and the web crate
    # forwards it.
    for fonts in ([], ["font-sans"], ["font-math"], ["font-handwritten"], ["font-dashboard"],
                  ["bundled-fonts", "font-dashboard"]):
        run(["cargo", "check", "--locked", "-p", PACKAGES[1], "--lib", "--no-default-features",
             *(["--features", ",".join(fonts)] if fonts else [])])
    run(["cargo", "check", "--locked", "-p", PACKAGES[1], "--lib", "--profile", "test",
         "--features", "serde,test-internals,font-dashboard"])
    run(["cargo", "check", "--locked", "-p", "figgy", "--lib", "--target",
         "wasm32-unknown-unknown", "--features", "font-dashboard"])
    run(["cargo", "test", "--locked", "-p", PACKAGES[1], "--no-default-features",
         "--features", "helpers,test-internals", "--test", "no_bundled_fonts"])
    # Series kinds are additive Cargo features (#620): the renderer library
    # builds with none (checked above) and with each alone, the browser
    # and egui wrappers build without them, and a build without a kind
    # refuses its series by name.
    for kind in SERIES_KIND_FEATURES:
        run(["cargo", "check", "--locked", "-p", PACKAGES[1], "--lib", "--no-default-features",
             "--features", kind])
    run(["cargo", "check", "--locked", "-p", "figgy", "--lib", "--target",
         "wasm32-unknown-unknown", "--no-default-features"])
    # egui_figure forwards the kinds too (#620): it builds without them.
    run(["cargo", "check", "--locked", "-p", "egui_figure", "--lib", "--no-default-features"])
    run(["cargo", "check", "--locked", "-p", "egui_figure", "--lib", "--no-default-features",
         "--features", "map"])
    run(["cargo", "test", "--locked", "-p", PACKAGES[0], "--lib", "--no-default-features",
         "--features", "helpers", "--", "refused_without_the_feature"])
    # A build without any kind leaves their modules' WGSL out, so a path
    # that created one of their pipelines for every chart would fail there:
    # scatter and line charts draw, pick and export in that build.
    run(["cargo", "test", "--locked", "-p", PACKAGES[1], "--no-default-features",
         "--features", "helpers,bundled-fonts", "--test", "minimal_features"])
    # The model's tests also build without serde: a wire test is gated on it.
    run(["cargo", "check", "--locked", "-p", PACKAGES[0], "--lib", "--profile", "test",
         "--no-default-features"])
    # Compile the browser tests too; running them needs a WebGPU browser.
    # Every WASM test target is named `*_browser`; the other tests are native.
    run(["cargo", "check", "--locked", "--workspace", "--target", "wasm32-unknown-unknown",
         "--test", "*_browser"])
    env = os.environ.copy()
    env["RUSTDOCFLAGS"] = env.get("RUSTDOCFLAGS", "") + " -D rustdoc::broken_intra_doc_links -D rustdoc::private_intra_doc_links"
    run(["cargo", "doc", "--locked", "--no-deps", "--all-features",
         "-p", PACKAGES[0], "-p", PACKAGES[1]], env=env)
    # Catch links to native-only methods in the separate WASM API pages.
    run(["cargo", "doc", "--locked", "--no-deps", "--features", "serde",
         "-p", PACKAGES[1], "--target", "wasm32-unknown-unknown"], env=env)


def locked_external_packages(lock):
    return {(p["name"], p["version"], p["source"], p.get("checksum"))
            for p in tomllib.loads(lock.read_text())["package"] if "source" in p}


def audit_archive(archive, source):
    """Keep distributable code, licenses and docs complete without gallery payload."""
    with tarfile.open(archive) as package:
        files = {str(PurePosixPath(m.name).relative_to(archive.stem)): m
                 for m in package.getmembers() if m.isfile()}
        required = {"Cargo.toml", "Cargo.toml.orig", "Cargo.lock", "README.md",
                    "LICENSE-MIT", "LICENSE-APACHE"}
        required.update(p.name for p in source.glob("*.md"))
        for directory in ("src", "fonts", "examples", "tests"):
            required.update(p.relative_to(source).as_posix()
                            for p in (source / directory).rglob("*") if p.is_file())
        missing = required - files.keys()
        extra = files.keys() - required - {".cargo_vcs_info.json"}
        if missing or extra:
            raise RuntimeError(f"{archive.name}: missing {sorted(missing)}; unexpected {sorted(extra)}")
        # Guides remain readable after extraction. Repository-only assets and
        # sibling-crate links must use public URLs, not broken relative paths.
        links = audit_document_links(
            archive.name, files,
            lambda name: package.extractfile(files[name]).read().decode("utf-8"))
        result = {"archive": archive.name, "bytes": archive.stat().st_size,
                  "sha256": hashlib.sha256(archive.read_bytes()).hexdigest(),
                  "files": sorted(files), "relative_document_links": links}
        report(f"PASS: {archive.name}: {len(files)} files, {result['bytes']} bytes; "
               f"licenses, source resources and {links} relative document links verified")
        return result


# The GPU numeric tests (#47): the CPU and GPU place points and lines alike
# at every magnitude, the f64 residual pick selects the right index, the
# projection oracles match bit for bit, and the shared shader blocks agree
# with their CPU twins. Each entry names the renderer features it runs with
# (the full run's, so the binaries are shared), the test target and the
# test; `None` runs the whole binary.
NUMERIC_TESTS = (
    ("serde,test-internals", ["--test", "pick_draw_agreement"],
     "cpu_and_gpu_place_points_alike_at_every_magnitude"),
    ("serde,test-internals", ["--test", "line_area_step"], "log_axis_places_lines_at_every_magnitude"),
    ("serde,test-internals", ["--test", "pick_draw_agreement"],
     "probability_axis_places_points_at_every_tail"),
    ("serde,test-internals", ["--lib"], "gpu_pick::tests::exact_gpu_f64_residual_selects_point_index"),
    ("serde,test-internals", ["--lib"],
     "gpu_pick::tests::split_linear_projection_preserves_independent_hi_lo_subtraction"),
    ("serde,test-internals", ["--lib"],
     "renderer::tests::contour_projection_matches_fixed_four_step_gpu_oracle"),
    ("serde,test-internals", ["--lib"],
     "data_render::tests::gpu_transform_uses_auto_fit_ssot_bounds_bit_for_bit"),
    ("serde,test-internals", ["--test", "shader_consistency"], None),
)


def numeric_checks(cwd):
    """Run the GPU numeric tests first and raise on the first red one: a
    precision regression is not qualified by the hour of tests that follows,
    so this step is the exception to the policy that a failed binary must
    not hide the others. Every listed name must produce its result line, so
    a renamed or feature-gated test cannot drop out of the set silently."""
    for features, target, name in NUMERIC_TESTS:
        args = ["cargo", "test", "--offline", "--locked", "-p", "figgy-renderer",
                "--features", features, *target]
        if name is None:
            args += ["--", "--nocapture", "--test-threads=1"]
        else:
            args += [name, "--", "--exact", "--nocapture", "--test-threads=1"]
        label = name or f"{target[-1]} (whole binary)"
        try:
            output = run(args, cwd=cwd, collect=True)
        except subprocess.CalledProcessError as error:
            raise RuntimeError(f"GPU numeric test red: {label} ({error})") from None
        # `--nocapture` interleaves the test's own output between its name
        # and its verdict, so the result summary is the line to read.
        if name is None:
            ran = "running 0 tests" not in output and "test result: ok." in output
        else:
            ran = "running 1 test" in output and "test result: ok. 1 passed" in output
        if not ran:
            raise RuntimeError(f"GPU numeric test did not run: {label}")
        report(f"PASS: GPU numeric test {label}")


def gpu_failure_checks(cwd, *, missing_driver=None):
    env = os.environ.copy()
    if missing_driver is None:
        env["FIGGY_TEST_DISABLE_ADAPTERS"] = "1"
    else:
        env.update(WGPU_BACKEND="vulkan", VK_DRIVER_FILES=str(missing_driver),
                   VK_ICD_FILENAMES=str(missing_driver))
    cases = [
        (["--test", "gpu_required"], "required_gpu_initialization"),
        (["--test", "memory_scaling"],
         "gpu_occupancy_is_linear_in_input_bytes_at_one_byte_per_f32_byte"),
        (["--lib"], "data_render::tests::rgba_texture_upload_roundtrips_api"),
    ]
    for target, name in cases:
        # The packaged crate drops the self dev-dependency that turns on
        # `test-internals`, so the feature is named here as in the numeric
        # checks above.
        args = ["cargo", "test", "--offline", "--locked", "-p", "figgy-renderer",
                "--features", "serde,test-internals", *target, name, "--", "--exact",
                "--nocapture"]
        report(f"+ expected GPU failure: {shlex.join(args)}")
        result = subprocess.run(args, cwd=cwd, env=env, text=True,
                                encoding="utf-8", errors="replace",
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        output = result.stdout
        if (result.returncode == 0 or "running 1 test" not in output
                or "required GPU test: adapter initialization failed" not in output
                or f"test {name} ... FAILED" not in output):
            report(output)
            raise RuntimeError(f"{name}: missing driver did not fail the intended GPU test")
        report(f"PASS: {name} failed on adapter initialization (exit {result.returncode})")


def test_targets(extracted):
    """The integration test binaries of the extracted packages."""
    metadata = json.loads(run(["cargo", "metadata", "--offline", "--no-deps",
                               "--format-version", "1"], cwd=extracted, capture=True))
    return sorted({target["name"] for package in metadata["packages"]
                   for target in package["targets"] if "test" in target["kind"]})


def owned_targets(targets):
    """The binaries the named shards own (`HEAVY`). One missing from
    `targets` is an error, so a renamed suite cannot drop out of CI."""
    missing = sorted(set(HEAVY) - set(targets))
    if missing:
        raise RuntimeError(f"shard test binaries not found: {missing}")
    return set(HEAVY)


def main_shard(name):
    """The `MAIN_SHARDS` entry that runs the unowned binary `name` where the
    layout splits them: a hash of the name alone, so a new test file gets a
    shard without any list and no other binary moves when one is added,
    removed or renamed."""
    return MAIN_SHARDS[hashlib.sha256(name.encode()).digest()[0] % len(MAIN_SHARDS)]


def test_arguments(names):
    """`--test` arguments for `names`. An empty selection is an error: cargo
    would read the missing target arguments as every target."""
    if not names:
        raise RuntimeError("a shard selects no test binary")
    return [arg for name in names for arg in ("--test", name)]


def shard_targets(shard, targets, layout):
    """The cargo target arguments `shard` runs out of `targets` in `layout`:
    a named shard its own binaries, `main` the binaries no named shard owns
    (its share of them where the layout has `main-rest`), a library shard
    the library, `all` everything."""
    owned = owned_targets(targets)
    if shard == "all":
        return ["--lib", "--tests"]
    if shard not in layout_shards(layout):
        raise RuntimeError(f"the {layout} layout has no {shard} shard")
    if shard in LIB_SHARDS:
        return ["--lib"]
    if shard in MAIN_SHARDS:
        split = "main-rest" in LAYOUTS[layout]
        return test_arguments([name for name in targets if name not in owned
                               and (not split or main_shard(name) == shard)])
    return test_arguments(LAYOUTS[layout][shard])


def shard_filters(shard, layout):
    """The libtest arguments that pick a filtered shard's tests
    (`FILTER_SPLITS`) where `layout` has both shards of the pair: `lib` and
    `picks` their strings as filters, `lib-rest` and `picks-rest` the same
    strings skipped."""
    if shard == "all":
        return []
    shards = layout_shards(layout)
    for only, (rest, names) in FILTER_SPLITS.items():
        if only in shards and rest in shards:
            if shard == only:
                return list(names)
            if shard == rest:
                return [arg for name in names for arg in ("--skip", name)]
    return []


def repository_runs(shard, targets, bins=False):
    """The cargo commands of a repository shard, out of the workspace's test
    binaries `targets`. Every command names the whole workspace and the same
    features, so Cargo resolves the features the unsharded run resolves; a
    shard narrows the run by target arguments only. For that reason `lib`
    runs all three members' unit tests: Cargo cannot select one member's
    library without `-p`, which would change the feature resolution.
    `main` also builds the examples, as the unsharded `cargo test` does
    (`--examples` on `cargo test` would build them as test harnesses
    instead), and tests the workspace's binaries when it has any (`bins`)."""
    # figgy-geo's GeoParquet reader is off by default; its tests run here.
    # egui_figure's `bio` and `map` are off by default; the Figure and
    # MapPlot tests need them.
    scope = ["--locked", "--workspace", "--features",
             f"{PACKAGES[1]}/serde,figgy-geo/geoparquet,egui_figure/bio,egui_figure/map"]
    base = ["cargo", "test", *scope, "--no-fail-fast"]
    threads = ["--", "--test-threads=1"]
    owned = owned_targets(targets)
    if shard == "all":
        return [[*base, *threads]]
    if shard == "lib":
        return [[*base, "--lib", *threads], [*base, "--doc", *threads]]
    if shard == "heavy":
        return [[*base, *test_arguments(sorted(owned)), *threads]]
    rest = test_arguments([name for name in targets if name not in owned])
    return [[*base, *(["--bins"] if bins else []), *rest, *threads],
            ["cargo", "build", *scope, "--profile", "test", "--examples"]]


# The target kinds `repository_runs` places in a shard. Another kind in the
# workspace (a bench, for one) fails the stage until a shard owns it.
REPOSITORY_KINDS = {"lib", "rlib", "cdylib", "bin", "example", "test", "custom-build"}


def repository(shard="all"):
    """The repository job's workspace tests (`repository_runs`). A failed
    command does not hide the next one; the stage still fails."""
    metadata = json.loads(run(["cargo", "metadata", "--locked", "--no-deps",
                               "--format-version", "1"], capture=True))
    kinds = {(kind, target["name"]) for package in metadata["packages"]
             for target in package["targets"] for kind in target["kind"]}
    unknown = sorted(pair for pair in kinds if pair[0] not in REPOSITORY_KINDS)
    if unknown:
        raise RuntimeError(f"targets no repository shard runs: {unknown}")
    targets = sorted(name for kind, name in kinds if kind == "test")
    bins = any(kind == "bin" for kind, _ in kinds)
    failures = []
    for args in repository_runs(shard, targets, bins):
        try:
            run(args)
        except subprocess.CalledProcessError as error:
            failures.append(str(error))
    if failures:
        raise RuntimeError("Repository tests failed:\n" + "\n".join(failures))
    report(f"PASS: workspace tests of the repository {shard} shard")


def semver():
    """The public API of the published packages against their latest
    versions on crates.io (cargo-semver-checks' default baseline, from the
    registry and not from git). The tool reads the release type from the
    two versions: a breaking change fails under a patch bump or an
    unchanged version, and passes under a 0.x minor bump."""
    installed = run(["cargo", "semver-checks", "--version"], capture=True).split()[-1]
    if installed != SEMVER_CHECKS_VERSION:
        raise RuntimeError(f"cargo-semver-checks {installed} is installed; "
                           f"this stage runs {SEMVER_CHECKS_VERSION}")
    run(["cargo", "semver-checks", *(arg for name in PACKAGES for arg in ("--package", name))])
    report("PASS: no breaking change the versions do not allow, against crates.io")


def package_directory():
    """Where the packages are extracted: `FIGGY_PACKAGE_DIR` when set (a
    fixed path, so CI can cache its `target/`; the sources are replaced and
    `target/` kept), else a new temporary directory."""
    fixed = os.environ.get("FIGGY_PACKAGE_DIR")
    if not fixed:
        return tempfile.TemporaryDirectory(prefix="figgy-packages-")
    directory = Path(fixed).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for entry in directory.iterdir():
        if entry.name != "target":
            shutil.rmtree(entry) if entry.is_dir() else entry.unlink()

    class Fixed:
        def __enter__(self):
            return str(directory)

        def __exit__(self, *exc):
            return False

    return Fixed()


def packages(allow_dirty, shard="all", layout=None):
    # Fetch the locked graph, including test dependencies, before offline extraction.
    run(["cargo", "fetch", "--locked"])
    metadata = json.loads(run(["cargo", "metadata", "--locked", "--no-deps",
                               "--format-version", "1"], capture=True))
    by_name = {p["name"]: p for p in metadata["packages"]}
    args = ["cargo", "package", "--locked", "-p", PACKAGES[0], "-p", PACKAGES[1]]
    if allow_dirty:
        args.append("--allow-dirty")
    run(args)
    audits = []
    for name in PACKAGES:
        info = by_name[name]
        archive = Path(metadata["target_directory"]) / "package" / f"{name}-{info['version']}.crate"
        audits.append(audit_archive(archive, Path(info["manifest_path"]).parent))
    (RESULTS / "package-audit.json").write_text(json.dumps(audits, indent=2) + "\n", encoding="utf-8")
    # A directory outside the checkout catches accidental sibling/source dependencies.
    with package_directory() as directory:
        extracted = Path(directory).resolve()
        if extracted.is_relative_to(ROOT):
            raise RuntimeError("TMPDIR must be outside the source checkout")
        # Test binaries embed CARGO_MANIFEST_DIR. Reusing a target directory from
        # another temporary checkout can retain its now-deleted absolute paths.
        # Give this extraction its own build output as well as its own sources.
        os.environ["CARGO_TARGET_DIR"] = str(extracted / "target")
        if os.name == "nt" and (warp := os.environ.get("FIGGY_TEST_WARP_DLL")):
            for path in (extracted / "target/debug", extracted / "target/debug/deps"):
                path.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(warp, path / "d3d10warp.dll")
                if dxc := os.environ.get("FIGGY_TEST_DXC_DIR"):
                    for dll in ("dxcompiler.dll", "dxil.dll"):
                        shutil.copyfile(Path(dxc) / dll, path / dll)
        members = [f"{name}-{by_name[name]['version']}" for name in PACKAGES]
        for member in members:
            archive = Path(metadata["target_directory"]) / "package" / f"{member}.crate"
            with tarfile.open(archive) as package:
                package.extractall(extracted, filter="data")
        (extracted / "Cargo.toml").write_text(
            '[workspace]\nresolver = "3"\nmembers = ' + json.dumps(members)
            + '\n[patch.crates-io]\nfiggy-model = { path = ' + json.dumps(members[0]) + ' }\n\n'
            + TEST_PROFILE)
        shutil.copyfile(ROOT / "Cargo.lock", extracted / "Cargo.lock")
        # Normalize only local workspace identities; no external dependency upgrades.
        run(["cargo", "metadata", "--offline", "--format-version", "1"],
            cwd=extracted, capture=True)
        added = locked_external_packages(extracted / "Cargo.lock") - locked_external_packages(ROOT / "Cargo.lock")
        if added:
            raise RuntimeError(f"extracted tests changed locked dependencies: {added}")
        # The renderer's own tests enable `test-internals` through a path
        # dev-dependency on itself, which `cargo package` strips, so the
        # extracted tests name the feature; otherwise the CPU-twin tests
        # silently drop out of the packaged run (#47).
        # `map` (#699) is off by default; the self dev-dependency turns it
        # on for the renderer's tests and is stripped the same way.
        features = ("figgy-model/serde,figgy-renderer/serde,figgy-renderer/test-internals,"
                    "figgy-renderer/map")
        base = ["cargo", "test", "--offline", "--locked", "--workspace", "--features", features]
        # Record the actual backend and adapter even when all tests pass.
        run(["cargo", "test", "--offline", "--locked", "-p", "figgy-renderer",
             "--features", "serde", "--test", "gpu_required", "--", "--nocapture",
             "--test-threads=1"], cwd=extracted)
        targets = shard_targets(shard, test_targets(extracted), layout)
        whole = shard in WHOLE_SHARDS
        # The GPU numeric tests come first and a red one raises at once; the
        # full run below repeats them with the same binaries.
        if whole:
            numeric_checks(extracted)
        # A failed unit-test binary must not hide independent chart integration
        # tests or doctests (the numeric step above is the one exception).
        # Collect failures, but keep the final exit nonzero.
        failures = []
        runs = [[*base, "--no-fail-fast", *targets, "--", "--test-threads=1", "--nocapture",
                 *shard_filters(shard, layout)]]
        if whole:
            runs.append([*base, "--no-fail-fast", "--doc"])
            # The optional Figgy Dashboard Sans (#527) is off in the runs
            # above; its tests run once more with it on.
            dashboard = ["cargo", "test", "--offline", "--locked", "-p", "figgy-renderer",
                         "--no-fail-fast", "--features",
                         "serde,test-internals,font-dashboard"]
            runs.append([*dashboard, "--test", "dashboard_font", "--", "--test-threads=1"])
            runs.append([*dashboard, "--lib", "--", "--test-threads=1", "dashboard_faces"])
            # DX12 shader packs (#975), off by default: recording and HLSL
            # for every figgy stage, and on Windows the byte-for-byte
            # equality with the HLSL wgpu-hal writes.
            runs.append(["cargo", "test", "--offline", "--locked", "-p", "figgy-renderer",
                         "--no-fail-fast", "--features", "serde,test-internals,map,dxil-pack",
                         "--lib", "--", "--test-threads=1", "--nocapture", "dxil_pack"])
            # A pack built by figgy-dxil (not packaged: built from the
            # checkout) draws and picks the same as no pack.
            run(["cargo", "build", "--locked", "-p", "figgy-dxil"], cwd=ROOT)
            tool = Path(os.environ["CARGO_TARGET_DIR"]) / "debug" / (
                "figgy-dxil.exe" if os.name == "nt" else "figgy-dxil")
            os.environ["FIGGY_DXIL_TOOL"] = str(tool)
            runs.append(["cargo", "test", "--offline", "--locked", "-p", "figgy-renderer",
                         "--no-fail-fast", "--features", "serde,test-internals,map,dxil-pack",
                         "--test", "dxil_pack", "--", "--test-threads=1", "--nocapture"])
        for args in runs:
            try:
                run(args, cwd=extracted)
            except subprocess.CalledProcessError as error:
                failures.append(str(error))
        if whole:
            try:
                gpu_failure_checks(extracted)
                if sys.platform.startswith("linux"):
                    gpu_failure_checks(extracted, missing_driver=extracted / "missing-vulkan-driver.json")
            except RuntimeError as error:
                failures.append(str(error))
        if failures:
            raise RuntimeError("Package verification failed:\n" + "\n".join(failures))
        if whole:
            report("PASS: extracted package tests, doctests, and missing-GPU failure checks")
        else:
            report(f"PASS: extracted package tests of the {shard} shard")


def main():
    global LOG
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", choices=("static", "packages", "repository", "semver"))
    parser.add_argument("--allow-dirty", action="store_true",
                        help="allow local uncommitted sources when creating archives")
    parser.add_argument("--shard", choices=sorted({*PACKAGE_SHARDS, *REPOSITORY_SHARDS}),
                        default="all",
                        help="the tests to run (packages and repository stages)")
    parser.add_argument("--layout", choices=sorted(LAYOUTS),
                        default={"win32": "Windows", "darwin": "macOS"}.get(sys.platform, "Linux"),
                        help="the runner's set of package shards (default: this platform's)")
    args = parser.parse_args()
    shards = {"packages": ("all", *layout_shards(args.layout)),
              "repository": REPOSITORY_SHARDS}.get(args.stage, ("all",))
    if args.shard not in shards:
        parser.error(f"the {args.stage} stage has no {args.shard} shard")
    RESULTS.mkdir(parents=True, exist_ok=True)
    images = RESULTS / "images"
    images.mkdir(exist_ok=True)
    for key in ("FIGGY_PROBE_DIR", "FIGGY_LAYOUT_PROBE_DIR", "FIGGY_FIELD_DIAGNOSTIC_ARTIFACT_DIR",
                "FIGGY_INTERACTION_ARTIFACTS"):
        os.environ.setdefault(key, str(images))
    os.environ.setdefault("FIGGY_SHADER_COMPILE_REPORT", str(RESULTS / "shader-compilation-native.json"))
    log_name = args.stage if args.shard == "all" else f"{args.stage}-{args.shard}"
    with (RESULTS / f"{log_name}.log").open("w", encoding="utf-8") as log:
        LOG = log
        report(f"Platform: {sys.platform}; requested backend: {os.environ.get('WGPU_BACKEND', 'automatic')}")
        try:
            if args.stage == "static":
                static()
            elif args.stage == "repository":
                repository(args.shard)
            elif args.stage == "semver":
                semver()
            else:
                packages(args.allow_dirty, args.shard, args.layout)
        except Exception as error:
            report(f"FAIL: {error}")
            raise
        finally:
            LOG = None


if __name__ == "__main__":
    main()
