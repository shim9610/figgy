import tempfile
import unittest
from pathlib import Path

import verify

MANIFEST = '[package]\nname = "figgy-renderer"\ninclude = ["/Cargo.toml", "/*.md", "/src/**", "/tests/**"]\n'


def crate_with(case, files):
    temporary = tempfile.TemporaryDirectory()
    case.addCleanup(temporary.cleanup)
    root = Path(temporary.name)
    crate = root / "crates" / "renderer"
    crate.mkdir(parents=True)
    (crate / "Cargo.toml").write_text(MANIFEST)
    for name, text in files.items():
        path = crate / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    return crate


class PackageReads(unittest.TestCase):
    def test_the_repository_packages_read_only_what_they_carry(self):
        verify.check_package_reads()

    def test_reads_inside_the_package_pass(self):
        crate = crate_with(self, {
            "src/lib.rs": '#![doc = include_str!("../README.md")]\n'
                          '#[path = "../tests/support/gpu.rs"]\nmod gpu;\n',
            "tests/support/scene.rs": 'include_bytes!("../fonts/A.ttf");\n'
                                      'include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/x.rs"));\n'
                                      'let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/out");\n',
        })
        self.assertEqual(verify.package_read_findings(crate), [])

    def test_a_sibling_crate_file_is_found(self):
        # The #866 case: a test font read from the web crate.
        crate = crate_with(self, {"tests/support/scene.rs":
                            'include_bytes!("../../../web/tests/fonts/K.ttf")\n'})
        findings = verify.package_read_findings(crate)
        self.assertEqual(len(findings), 1)
        self.assertIn("scene.rs:1", findings[0])
        self.assertIn("../web/tests/fonts/K.ttf", findings[0])

    def test_runtime_paths_that_leave_the_crate_are_found(self):
        # The a7947e5c case: a test read the model's source through `../model`.
        crate = crate_with(self, {"tests/a.rs": 'let p = Path::new(env!("CARGO_MANIFEST_DIR"))\n'
                                          '    .join("../model/src/size_legend.rs");\n',
                            "tests/b.rs": 'let p = Path::new(env!("CARGO_MANIFEST_DIR")).parent();\n'})
        findings = verify.package_read_findings(crate)
        self.assertEqual(len(findings), 2)
        self.assertIn("tests/a.rs:1", findings[0])
        self.assertIn("tests/b.rs:1", findings[1])

    def test_unpackaged_files_and_path_modules_are_found(self):
        crate = crate_with(self, {"src/lib.rs": 'include_str!("../gallery/x.svg");\n'
                                          '#[path = "../../web/src/m.rs"]\nmod m;\n'
                                          'include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/ci/", "a.txt"));\n'})
        self.assertEqual(len(verify.package_read_findings(crate)), 3)


if __name__ == "__main__":
    unittest.main()
