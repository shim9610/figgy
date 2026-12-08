import json
import re
import subprocess
import unittest

import verify

# The shards CI runs: `all` is the local, unsharded run.
CI_SHARDS = [shard for shard in verify.PACKAGE_SHARDS if shard != "all"]
REPOSITORY_SHARDS = [shard for shard in verify.REPOSITORY_SHARDS if shard != "all"]


def workspace_targets(packages=None):
    """The checkout's test binaries by kind, from `cargo metadata`."""
    metadata = json.loads(subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=verify.ROOT,
        check=True, text=True, encoding="utf-8", stdout=subprocess.PIPE).stdout)
    return sorted({target["name"] for package in metadata["packages"]
                   if packages is None or package["name"] in packages
                   for target in package["targets"] if "test" in target["kind"]})


def package_cover(targets):
    """Each unit the package shards run (`--lib` or a test binary) with the
    shards that run it and the part each runs: `whole`, or the strings it
    filters by (`only`) or skips (`skip`)."""
    cover = {}
    for shard in CI_SHARDS:
        args = verify.shard_targets(shard, targets)
        filters = verify.shard_filters(shard)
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

    def assert_package_shards_partition(self, targets):
        """The union of the shards is the unsharded set (`--lib` and every
        binary), and no test runs in two shards: a unit is run whole by one
        shard, or by one shard that filters and one that skips the same
        strings, which libtest makes complementary."""
        cover = package_cover(targets)
        self.assertEqual(sorted(cover), sorted(["--lib", *targets]))
        for unit, runs in cover.items():
            parts = sorted(part for _, part in runs)
            if parts == [("whole",)]:
                continue
            self.assertEqual([part[0] for part in parts], ["only", "skip"], (unit, runs))
            self.assertEqual(parts[0][1], parts[1][1], (unit, runs))
            self.assertTrue(parts[0][1], (unit, runs))

    def test_every_test_runs_in_exactly_one_shard(self):
        self.assert_package_shards_partition(self.TARGETS)

    def test_the_checkout_s_package_tests_run_in_exactly_one_shard(self):
        targets = workspace_targets(verify.PACKAGES)
        self.assertGreater(len(targets), 60)
        self.assert_package_shards_partition(targets)
        # Both halves of the unowned binaries have work to do.
        for shard in verify.MAIN_SHARDS:
            self.assertGreater(len(verify.shard_targets(shard, targets)), 40)

    def test_a_new_test_file_joins_one_shard_and_moves_no_other(self):
        before = package_cover(self.TARGETS)
        targets = sorted([*self.TARGETS, "a_test_file_added_later"])
        self.assert_package_shards_partition(targets)
        after = package_cover(targets)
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
        self.assertEqual([shard for shard in CI_SHARDS if shard in verify.WHOLE_SHARDS], ["main"])
        self.assertIn("all", verify.WHOLE_SHARDS)

    def test_the_library_runs_only_in_its_shards_and_all_runs_everything(self):
        for shard in verify.LIB_SHARDS:
            self.assertEqual(verify.shard_targets(shard, self.TARGETS), ["--lib"])
        for shard in (*verify.MAIN_SHARDS, *verify.SHARDS):
            self.assertNotIn("--lib", verify.shard_targets(shard, self.TARGETS))
        self.assertEqual(verify.shard_targets("all", self.TARGETS), ["--lib", "--tests"])
        self.assertEqual(verify.shard_filters("all"), [])

    def test_the_filtered_shards_split_their_tests_exactly(self):
        for only, (rest, names) in verify.FILTER_SPLITS.items():
            self.assertTrue(names)
            self.assertEqual(verify.shard_filters(only), list(names))
            skipped = verify.shard_filters(rest)
            self.assertEqual(skipped[0::2], ["--skip"] * len(names))
            self.assertEqual(skipped[1::2], list(names))
            self.assertEqual(verify.shard_targets(only, self.TARGETS),
                             verify.shard_targets(rest, self.TARGETS))
        for shard in CI_SHARDS:
            if shard not in verify.FILTER_SPLITS and all(
                    shard != rest for rest, _ in verify.FILTER_SPLITS.values()):
                self.assertEqual(verify.shard_filters(shard), [])

    def test_a_renamed_shard_binary_cannot_drop_out(self):
        for shard in ("all", *CI_SHARDS):
            with self.assertRaises(RuntimeError):
                verify.shard_targets(shard, ["category_axis", "vector_export"])
        with self.assertRaises(RuntimeError):
            verify.repository_runs("main", ["category_axis", "vector_export"])

    def test_a_shard_without_binaries_is_an_error_not_a_full_run(self):
        # Cargo reads a run without target arguments as every target.
        owned = sorted({name for names in verify.SHARDS.values() for name in names})
        with self.assertRaises(RuntimeError):
            verify.shard_targets("main", owned)
        with self.assertRaises(RuntimeError):
            verify.repository_runs("main", owned)


class RepositoryShards(unittest.TestCase):
    def assert_repository_shards_partition(self, targets, bins):
        """The shards' union is what the unsharded `cargo test --workspace`
        runs (libraries, binaries, examples, every test binary, doctests),
        each in one shard, with the unsharded run's workspace and features."""
        [unsharded] = verify.repository_runs("all", targets, bins)
        self.assertEqual(unsharded, ["cargo", "test", "--locked", "--workspace", "--features",
                                     "figgy-renderer/serde", "--no-fail-fast", "--",
                                     "--test-threads=1"])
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
            self.assertEqual(heavy, sorted({n for names in verify.SHARDS.values() for n in names}))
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

    def test_the_package_matrix_is_the_package_shards_and_static(self):
        body, shards = self.matrix("packages")
        self.assertEqual(sorted(shards), sorted([*CI_SHARDS, "static"]))
        self.assertIn('python ci/verify.py packages --shard "$SHARD"', body)

    def test_the_repository_matrix_is_the_repository_shards(self):
        body, shards = self.matrix("repository")
        self.assertEqual(sorted(shards), sorted(REPOSITORY_SHARDS))
        self.assertIn('python ci/verify.py repository --shard "$SHARD"', body)


if __name__ == "__main__":
    unittest.main()
