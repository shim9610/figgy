#!/usr/bin/env python3
"""Tests for ci/npm_package.py: the package layout and manifest checks,
with stand-in wasm-pack outputs (no build, no network)."""
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import npm_package  # noqa: E402


def fake_pkg(root, marker):
    """A directory shaped like wasm-pack's `--target web` output."""
    root.mkdir(parents=True)
    for name in ("figgy.js", "figgy_bg.wasm", "figgy.d.ts", "figgy_bg.wasm.d.ts"):
        (root / name).write_text(f"{marker}:{name}", encoding="utf-8")
    for name in npm_package.PKG_SKIP:
        (root / name).write_text("wasm-pack's own", encoding="utf-8")
    (root / "snippets").mkdir()
    (root / "snippets" / "inline0.js").write_text(marker, encoding="utf-8")
    return root


def files(root):
    return sorted(p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file())


class ManifestTests(unittest.TestCase):
    def test_checked_in_manifest_matches_the_renderer_version(self):
        manifest = json.loads(npm_package.MANIFEST.read_text(encoding="utf-8"))
        renderer = npm_package.cargo_version(
            npm_package.ROOT / "crates" / "renderer" / "Cargo.toml")
        npm_package.check_manifest(manifest, renderer)
        self.assertEqual(manifest["name"], "figgyplot")

    def test_dist_tag_follows_the_prerelease_word(self):
        self.assertEqual(npm_package.dist_tag("0.20.0-beta.1"), "beta")
        self.assertEqual(npm_package.dist_tag("1.0.0-rc.2"), "rc")
        self.assertEqual(npm_package.dist_tag("0.20.0"), "latest")

    def test_a_prerelease_without_its_tag_is_refused(self):
        manifest = {"name": "figgyplot", "version": "0.20.0-beta.1", "publishConfig": {}}
        with self.assertRaisesRegex(RuntimeError, "publishConfig.tag"):
            npm_package.check_manifest(manifest, "0.20.0-beta.1")

    def test_a_release_under_a_beta_tag_is_refused(self):
        manifest = {"name": "figgyplot", "version": "0.20.0", "publishConfig": {"tag": "beta"}}
        with self.assertRaisesRegex(RuntimeError, "publishConfig.tag"):
            npm_package.check_manifest(manifest, "0.20.0")

    def test_a_version_other_than_the_renderer_is_refused(self):
        manifest = {"name": "figgyplot", "version": "0.19.0", "publishConfig": {"tag": "latest"}}
        with self.assertRaisesRegex(RuntimeError, "differs"):
            npm_package.check_manifest(manifest, "0.20.0-beta.1")

    def test_the_web_licence_carries_every_embedded_font_notice(self):
        # crates/web/LICENSE ships in the npm package and in wasm-pack's
        # output; it lost the math font's notice when only the root copy
        # gained it (6a6885b5).
        root = (npm_package.ROOT / "LICENSE").read_text(encoding="utf-8")
        self.assertEqual((npm_package.WEB / "LICENSE").read_text(encoding="utf-8"), root)
        for name in ("Liberation Sans", "New Computer Modern Math", "Dewdrop Pen",
                     "Figgy Dashboard Sans"):
            self.assertIn(name, root)

    def test_the_web_crate_version_is_read_from_its_package_table(self):
        version = npm_package.cargo_version(npm_package.WEB / "Cargo.toml")
        self.assertRegex(version, r"^\d+\.\d+\.\d+")


class ToolTests(unittest.TestCase):
    def test_a_missing_command_is_named(self):
        with self.assertRaisesRegex(RuntimeError, "no-such-tool-xyz not found"):
            npm_package.tool("no-such-tool-xyz")


class LayoutTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_both_builds(self):
        out = self.root / "figgyplot"
        manifest = npm_package.assemble(
            out, fake_pkg(self.root / "d", "default"), fake_pkg(self.root / "f", "full"))
        build = ["figgy-chart.d.ts", "figgy-chart.js", "figgy-types.d.ts",
                 "pkg/figgy.d.ts", "pkg/figgy.js", "pkg/figgy_bg.wasm",
                 "pkg/figgy_bg.wasm.d.ts", "pkg/snippets/inline0.js"]
        self.assertEqual(files(out), sorted(
            build + ["full/" + name for name in build]
            + ["LICENSE", "LICENSE-APACHE", "LICENSE-MIT", "README.md", "package.json"]))
        # Each copy of the chart module sits beside its own build.
        self.assertEqual((out / "pkg" / "figgy.js").read_text(), "default:figgy.js")
        self.assertEqual((out / "full" / "pkg" / "figgy.js").read_text(), "full:figgy.js")
        chart = (out / "figgy-chart.js").read_text(encoding="utf-8")
        self.assertIn('from "./pkg/figgy.js"', chart)
        self.assertEqual((out / "full" / "figgy-chart.js").read_text(encoding="utf-8"), chart)
        written = json.loads((out / "package.json").read_text(encoding="utf-8"))
        self.assertEqual(written, manifest)
        self.assertIn("./full", written["exports"])
        for entry in written["exports"].values():
            for target in ([entry] if isinstance(entry, str) else entry.values()):
                self.assertTrue((out / target).is_file(), target)

    def test_without_the_full_build(self):
        out = self.root / "figgyplot"
        manifest = npm_package.assemble(out, fake_pkg(self.root / "d", "default"), None)
        self.assertFalse((out / "full").exists())
        self.assertNotIn("./full", manifest["exports"])
        self.assertNotIn("full/", manifest["files"])
        for entry in manifest["exports"].values():
            for target in ([entry] if isinstance(entry, str) else entry.values()):
                self.assertTrue((out / target).is_file(), target)

    def test_a_release_manifest_without_publish_config_is_reported(self):
        manifest = {"name": "figgyplot", "version": "0.20.0"}
        npm_package.check_manifest(manifest, "0.20.0")
        self.assertIn("(dist-tag latest)", npm_package.headline(manifest, Path("out")))

    def test_a_directory_that_is_not_wasm_pack_output_is_refused(self):
        empty = self.root / "empty"
        empty.mkdir()
        with self.assertRaisesRegex(RuntimeError, "no figgy.js"):
            npm_package.assemble(self.root / "figgyplot", empty, None)


if __name__ == "__main__":
    unittest.main()
