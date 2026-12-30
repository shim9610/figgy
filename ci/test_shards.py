import json
import re
import subprocess
import unittest

import verify

# The workflow's runner of each layout (`runner.os`).
RUNNERS = {"Linux": "ubuntu-24.04", "macOS": "macos-15", "Windows": "windows-2025"}
REPOSITORY_SHARDS = [shard for shard in verify.REPOSITORY_SHARDS if shard != "all"]


def workspace_targets(packages=None):
    """The checkout's test binaries by kind, from `cargo metadata`."""
    metadata = json.loads(subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=verify.ROOT,
        check=True, text=True, encoding="utf-8", stdout=subprocess.PIPE).stdout)
    return sorted({target["name"] for package in metadata["packages"]
                   if packages is None or package["name"] in packages
                   for target in package["targets"] if "test" in target["kind"]})


def package_cover(targets, layout):
    """Each unit the package shards of `layout` run (`--lib` or a test
    binary) with the shards that run it and the part each runs: `whole`, or
    the strings it filters by (`only`) or skips (`skip`)."""
    cover = {}
    for shard in verify.layout_shards(layout):
        args = verify.shard_targets(shard, targets, layout)
        filters = verify.shard_filters(shard, layout)
        if not filters:
            part = ("whole",)
        elif filters[0] == "--skip":
            assert filters[0::2] == ["--skip"] * (len(filters) // 2), filters
            part = ("skip", tuple(filters[1::2]))
        else:
            assert "--skip" not in filters, filters
            part = ("only", tuple(filters))
        units = [args[i + 1] for i, arg in enumerate(args) if arg == "--test"]
        units += [arg for arg in args if arg == "--lib"]
        assert len(units) == len(set(units)), args
        assert len(units) * 2 - args.count("--lib") == len(args), args
        for unit in units:
            cover.setdefault(unit, []).append((shard, part))
    return cover


def repository_cover(targets, bins=False):
    """Each unit the repository shards run with the shards that run it, and
    every command's workspace and feature arguments."""
    cover, scopes = {}, set()
    for shard in REPOSITORY_SHARDS:
        for args in verify.repository_runs(shard, targets, bins):
            cut = args.index("--") if "--" in args else len(args)
            cargo, libtest = args[:cut], args[cut:]
            scopes.add(tuple(cargo[2:6]))
            if cargo[1] == "build":
                assert cargo[6:] == ["--profile", "test", "--examples"], args
                units = ["examples"]
            else:
                assert libtest == ["--", "--test-threads=1"], args
                assert cargo[6] == "--no-fail-fast", args
                rest = cargo[7:]
                units = [rest[i + 1] for i, arg in enumerate(rest) if arg == "--test"]
                flags = [arg for arg in rest if arg in ("--lib", "--doc", "--bins")]
                assert len(units) * 2 + len(flags) == len(rest), args
                units += flags
            for unit in units:
                cover.setdefault(unit, []).append(shard)
    return cover, scopes


class ShardTargets(unittest.TestCase):
    TARGETS = ["annotation_layer", "category_axis", "decoration_oracle", "pick_draw_agreement",
               "shader_set_scenes", "theme_matrix", "vector_export"]

    def assert_package_shards_partition(self, targets, layout):
        """The union of the layout's shards is the unsharded set (`--lib`
        and every binary), and no test runs in two shards: a unit is run
        whole by one shard, or by one shard that filters and one that skips
        the same strings, which libtest makes complementary."""
        cover = package_cover(targets, layout)
        self.assertEqual(sorted(cover), sorted(["--lib", *targets]), layout)
        for unit, runs in cover.items():
            parts = sorted(part for _, part in runs)
            if parts == [("whole",)]:
                continue
            self.assertEqual([part[0] for part in parts], ["only", "skip"], (layout, unit, runs))
            self.assertEqual(parts[0][1], parts[1][1], (layout, unit, runs))
            self.assertTrue(parts[0][1], (layout, unit, runs))

    def test_every_test_runs_in_exactly_one_shard_of_each_layout(self):
        for layout in verify.LAYOUTS:
            self.assert_package_shards_partition(self.TARGETS, layout)

    def test_the_checkout_s_package_tests_run_in_exactly_one_shard_of_each_layout(self):
        targets = workspace_targets(verify.PACKAGES)
        self.assertGreater(len(targets), 60)
        for layout in verify.LAYOUTS:
            self.assert_package_shards_partition(targets, layout)
        # Both halves of the unowned binaries have work to do.
        for shard in verify.MAIN_SHARDS:
            self.assertGreater(len(verify.shard_targets(shard, targets, "Windows")), 40)

    def test_every_layout_s_named_shards_own_the_heavy_binaries(self):
        self.assertEqual(sorted(verify.LAYOUTS), sorted(RUNNERS))
        for layout, shards in verify.LAYOUTS.items():
            owned = sorted({name for names in shards.values() for name in names})
            self.assertEqual(owned, sorted(verify.HEAVY), layout)

    def test_the_layouts_split_what_was_long_on_their_runner(self):
        targets = workspace_targets(verify.PACKAGES)
        split = {layout: sorted(unit for unit, runs in package_cover(targets, layout).items()
                                if len(runs) == 2) for layout in verify.LAYOUTS}
        self.assertEqual(split, {"Linux": ["--lib"], "macOS": ["--lib", "pick_draw_agreement"],
                                 "Windows": ["--lib", "pick_draw_agreement"]})
        self.assertEqual({layout: len(verify.layout_shards(layout)) for layout in verify.LAYOUTS},
                         {"Linux": 6, "macOS": 7, "Windows": 10})
        # One `main` where the layout has no `main-rest`.
        for layout in ("Linux", "macOS"):
            self.assertEqual(verify.shard_targets("main", targets, layout).count("--test"),
                             len(targets) - len(verify.HEAVY))
            self.assertEqual(verify.shard_filters("picks", "Linux"), [])

    def test_a_new_test_file_joins_one_shard_and_moves_no_other(self):
        for layout in verify.LAYOUTS:
            before = package_cover(self.TARGETS, layout)
            targets = sorted([*self.TARGETS, "a_test_file_added_later"])
            self.assert_package_shards_partition(targets, layout)
            after = package_cover(targets, layout)
            [(shard, part)] = after.pop("a_test_file_added_later")
            self.assertIn(shard, verify.MAIN_SHARDS)
            self.assertEqual(part, ("whole",))
            self.assertEqual(after, before)

    def test_the_main_split_is_a_fixed_hash_of_the_name(self):
        # SHA-256 first byte, modulo the shard count: pinned so the hash
        # cannot change without this test changing.
        self.assertEqual(verify.main_shard("category_axis"), "main-rest")
        self.assertEqual(verify.main_shard("annotation_layer"), "main")
        self.assertEqual({verify.main_shard(name) for name in workspace_targets(verify.PACKAGES)},
                         set(verify.MAIN_SHARDS))

    def test_the_whole_run_checks_run_in_one_shard(self):
        # Doctests, the GPU numeric tests, Dashboard Sans, missing-GPU checks.
        for layout in verify.LAYOUTS:
            self.assertEqual([shard for shard in verify.layout_shards(layout)
                              if shard in verify.WHOLE_SHARDS], ["main"])
        self.assertIn("all", verify.WHOLE_SHARDS)

    def test_the_library_runs_only_in_its_shards_and_all_runs_everything(self):
        for layout in verify.LAYOUTS:
            for shard in verify.layout_shards(layout):
                args = verify.shard_targets(shard, self.TARGETS, layout)
                if shard in verify.LIB_SHARDS:
                    self.assertEqual(args, ["--lib"])
                else:
                    self.assertNotIn("--lib", args)
            self.assertEqual(verify.shard_targets("all", self.TARGETS, layout),
                             ["--lib", "--tests"])
            self.assertEqual(verify.shard_filters("all", layout), [])
        self.assertEqual(verify.shard_targets("all", self.TARGETS, None), ["--lib", "--tests"])
        self.assertEqual(verify.shard_filters("all", None), [])

    def test_the_filtered_shards_split_their_tests_exactly(self):
        for layout in verify.LAYOUTS:
            shards = verify.layout_shards(layout)
            paired = set()
            for only, (rest, names) in verify.FILTER_SPLITS.items():
                self.assertTrue(names)
                if rest not in shards:
                    continue
                paired |= {only, rest}
                self.assertEqual(verify.shard_filters(only, layout), list(names))
                skipped = verify.shard_filters(rest, layout)
                self.assertEqual(skipped[0::2], ["--skip"] * len(names))
                self.assertEqual(skipped[1::2], list(names))
                self.assertEqual(verify.shard_targets(only, self.TARGETS, layout),
                                 verify.shard_targets(rest, self.TARGETS, layout))
            for shard in shards:
                if shard not in paired:
                    self.assertEqual(verify.shard_filters(shard, layout), [])

    def test_a_layout_refuses_a_shard_it_does_not_have(self):
        for shard in ("main-rest", "picks-rest", "vector-export", "shader-scenes"):
            with self.assertRaises(RuntimeError):
                verify.shard_targets(shard, self.TARGETS, "Linux")

    def test_a_renamed_shard_binary_cannot_drop_out(self):
        for layout in verify.LAYOUTS:
            for shard in ("all", *verify.layout_shards(layout)):
                with self.assertRaises(RuntimeError):
                    verify.shard_targets(shard, ["category_axis", "vector_export"], layout)
        with self.assertRaises(RuntimeError):
            verify.repository_runs("main", ["category_axis", "vector_export"])

    def test_a_shard_without_binaries_is_an_error_not_a_full_run(self):
        # Cargo reads a run without target arguments as every target.
        for layout in verify.LAYOUTS:
            with self.assertRaises(RuntimeError):
                verify.shard_targets("main", sorted(verify.HEAVY), layout)
        with self.assertRaises(RuntimeError):
            verify.repository_runs("main", sorted(verify.HEAVY))


class RepositoryShards(unittest.TestCase):
    def assert_repository_shards_partition(self, targets, bins):
        """The shards' union is what the unsharded `cargo test --workspace`
        runs (libraries, binaries, examples, every test binary, doctests),
        each in one shard, with the unsharded run's workspace and features."""
        [unsharded] = verify.repository_runs("all", targets, bins)
        features = "figgy-renderer/serde,figgy-geo/geoparquet,egui_figure/bio,egui_figure/map"
        self.assertEqual(unsharded, ["cargo", "test", "--locked", "--workspace", "--features",
                                     features, "--no-fail-fast", "--", "--test-threads=1"])
        cover, scopes = repository_cover(targets, bins)
        self.assertEqual(scopes, {tuple(unsharded[2:6])})
        expected = ["--lib", "--doc", "examples", *targets, *(["--bins"] if bins else [])]
        self.assertEqual(sorted(cover), sorted(expected))
        self.assertTrue(all(len(shards) == 1 for shards in cover.values()), cover)
        return cover

    def test_every_workspace_target_runs_in_exactly_one_shard(self):
        targets = workspace_targets()
        self.assertGreater(len(targets), len(workspace_targets(verify.PACKAGES)))
        for bins in (False, True):
            cover = self.assert_repository_shards_partition(targets, bins)
            heavy = sorted(name for name, shards in cover.items() if shards == ["heavy"])
            self.assertEqual(heavy, sorted(verify.HEAVY))
            self.assertEqual(sorted(name for name, shards in cover.items() if shards == ["lib"]),
                             ["--doc", "--lib"])

    def test_a_new_test_file_joins_the_main_shard(self):
        targets = sorted([*workspace_targets(), "a_test_file_added_later"])
        cover = self.assert_repository_shards_partition(targets, False)
        self.assertEqual(cover["a_test_file_added_later"], ["main"])


class WorkflowMatrix(unittest.TestCase):
    """The workflow starts every shard `verify.py` defines, so none is
    defined and never run."""

    def matrix(self, job):
        text = (verify.ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        jobs = re.split(r"^  (\w+):$", text.split("\njobs:\n", 1)[1], flags=re.M)
        body = dict(zip(jobs[1::2], jobs[2::2]))[job]
        [shards] = re.findall(r"^\s+shard: \[(.*)\]$", body, flags=re.M)
        return body, [shard.strip() for shard in shards.split(",")]

    def test_the_semver_job_installs_the_version_the_stage_runs(self):
        text = (verify.ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        body = text.split("\n  semver:\n", 1)[1].split("\n  browser:\n", 1)[0]
        self.assertEqual(re.findall(r"SEMVER_CHECKS_VERSION: (\S+)", body),
                         [verify.SEMVER_CHECKS_VERSION])
        self.assertIn('cargo install --locked cargo-semver-checks --version '
                      '"$SEMVER_CHECKS_VERSION"', body)
        self.assertIn("python ci/verify.py semver", body)

    def test_each_runner_s_matrix_is_its_layout_and_static(self):
        body, shards = self.matrix("packages")
        [runners] = re.findall(r"^\s+os: \[(.*)\]$", body, flags=re.M)
        runners = [runner.strip() for runner in runners.split(",")]
        # macOS runs in `packages_macos`, with this job's environment and
        # steps, a few shards at a time.
        mac_body, mac_shards = self.matrix("packages_macos")
        [mac_runner] = re.findall(r"^\s+os: \[(.*)\]$", mac_body, flags=re.M)
        mac_runner = mac_runner.strip()
        self.assertEqual(sorted([*runners, mac_runner]), sorted(RUNNERS.values()))
        self.assertEqual(len(mac_shards), len(set(mac_shards)))
        self.assertIn("max-parallel:", mac_body)
        self.assertIn("env: *package-env", mac_body)
        self.assertIn("steps: *package-steps", mac_body)
        self.assertEqual(len(shards), len(set(shards)))
        excluded = re.findall(r"^          - os: (\S+)\n            shard: (\S+)$",
                              body.split("        exclude:\n", 1)[1].split("        include:\n")[0],
                              flags=re.M)
        self.assertEqual(len(excluded), len(set(excluded)))
        self.assertTrue(all(runner in runners and shard in shards for runner, shard in excluded))
        for layout, runner in RUNNERS.items():
            runs = (mac_shards if runner == mac_runner else
                    [shard for shard in shards if (runner, shard) not in excluded])
            self.assertEqual(sorted(runs), sorted([*verify.layout_shards(layout), "static"]),
                             runner)
        self.assertIn("LAYOUT: ${{ runner.os }}", body)
        self.assertIn('python ci/verify.py packages --shard "$SHARD" --layout "$LAYOUT"', body)

    def test_the_repository_matrix_is_the_repository_shards(self):
        body, shards = self.matrix("repository")
        self.assertEqual(sorted(shards), sorted(REPOSITORY_SHARDS))
        self.assertIn('python ci/verify.py repository --shard "$SHARD"', body)


if __name__ == "__main__":
    unittest.main()
