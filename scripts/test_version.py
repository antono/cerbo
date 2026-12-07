"""Tests of scripts/version.py: `python3 -m unittest scripts/test_version.py`."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from version import auto_level, bumped, commit_level, dev_version, set_cargo_version  # noqa: E402


class CommitLevel(unittest.TestCase):
    def test_types(self):
        self.assertEqual(commit_level("feat(desktop): add About"), "minor")
        self.assertEqual(commit_level("fix: crash"), "patch")
        self.assertEqual(commit_level("chore(flake): update inputs"), "patch")
        self.assertEqual(commit_level("Merge branch 'x'"), "patch")

    def test_breaking(self):
        self.assertEqual(commit_level("feat(vault)!: flat layout"), "major")
        self.assertEqual(commit_level("fix: x\n\nBREAKING CHANGE: gone"), "major")
        self.assertEqual(commit_level("fix: x\n\nBREAKING-CHANGE: gone"), "major")

    def test_release_commit_does_not_count(self):
        self.assertIsNone(commit_level("chore(release): bump version to 0.1.0"))


class AutoLevel(unittest.TestCase):
    def test_highest_wins(self):
        self.assertEqual(auto_level(["fix: a", "feat: b"], (1, 2, 3)), "minor")
        self.assertEqual(auto_level(["feat: b", "refactor!: c"], (1, 2, 3)), "major")

    def test_zero_major_moves_one_down(self):
        self.assertEqual(auto_level(["feat!: c"], (0, 1, 0)), "minor")
        self.assertEqual(auto_level(["feat: b"], (0, 1, 0)), "patch")
        self.assertEqual(auto_level(["fix: a"], (0, 1, 0)), "patch")

    def test_nothing_to_release(self):
        self.assertIsNone(auto_level([], (0, 1, 0)))
        self.assertIsNone(auto_level(["chore(release): bump version to 0.1.0"], (0, 1, 0)))


class Bumped(unittest.TestCase):
    def test_levels(self):
        self.assertEqual(bumped((0, 1, 37), "patch"), "0.1.38")
        self.assertEqual(bumped((0, 1, 37), "minor"), "0.2.0")
        self.assertEqual(bumped((1, 3, 7), "major"), "2.0.0")


class DevVersion(unittest.TestCase):
    def test_between_releases(self):
        self.assertEqual(dev_version("v0.1.0-137-g03f65c3"), "0.1.0+137.g03f65c3")
        self.assertEqual(dev_version("v0.1.0-137-g03f65c3-dirty"), "0.1.0+137.g03f65c3.dirty")

    def test_on_a_release(self):
        self.assertEqual(dev_version("v0.2.0-0-gabcdef1"), "0.2.0")
        self.assertEqual(dev_version("v0.2.0-0-gabcdef1-dirty"), "0.2.0+0.gabcdef1.dirty")


class SetCargoVersion(unittest.TestCase):
    TOML = '[package]\nname = "cerbo"\nversion = "0.1.0"\n\n[package.metadata.cerbo]\nrelease-rev-count = 265\n\n[dependencies]\nx = { version = "1" }\n'

    def test_package_version_and_count(self):
        out = set_cargo_version(self.TOML, "0.2.0", 400)
        self.assertIn('version = "0.2.0"\n', out)
        self.assertIn("release-rev-count = 400\n", out)
        self.assertIn('x = { version = "1" }', out)

    def test_count_left_alone_when_not_given(self):
        self.assertIn("release-rev-count = 265", set_cargo_version(self.TOML, "0.2.0", None))


if __name__ == "__main__":
    unittest.main()
