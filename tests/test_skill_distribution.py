"""Public packaging checks for the portable Agent Skills collection."""

from pathlib import Path
import json
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]


class SkillDistributionTests(unittest.TestCase):
    def test_collection_contains_expected_portable_workflows(self):
        expected = {
            "capture-screenshot",
            "plan-demo",
            "edit-demo-video",
            "record-demo",
            "verify-demo",
            "takequill-setup",
        }
        actual = {p.parent.name for p in (ROOT / "skills").glob("*/SKILL.md")}
        self.assertTrue(expected <= actual, f"missing skills: {sorted(expected - actual)}")

    def test_every_skill_has_valid_front_matter_and_takequill_commands(self):
        for path in sorted((ROOT / "skills").glob("*/SKILL.md")):
            with self.subTest(skill=path.parent.name):
                content = path.read_text(encoding="utf-8")
                self.assertTrue(content.startswith("---\n"))
                self.assertRegex(content, r"(?m)^name: [a-z0-9-]+$")
                self.assertRegex(content, r"(?m)^description: .+$")
                if path.parent.name != "plan-demo":
                    self.assertIn("takequill", content.lower())
                self.assertTrue(content.endswith("\n"))

    def test_each_skill_name_matches_its_directory(self):
        for path in sorted((ROOT / "skills").glob("*/SKILL.md")):
            with self.subTest(skill=path.parent.name):
                name = re.search(r"(?m)^name: ([a-z0-9-]+)$", path.read_text(encoding="utf-8"))
                self.assertIsNotNone(name)
                self.assertEqual(name.group(1), path.parent.name)

    def test_codex_plugin_manifest_points_at_canonical_skills(self):
        manifest = json.loads((ROOT / ".codex-plugin" / "plugin.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["name"], "takequill")
        self.assertEqual(manifest["license"], "MIT")
        self.assertEqual(manifest["skills"], "./skills/")

    def test_capture_skills_use_the_implemented_cli_and_require_a_chosen_source(self):
        screenshot = (ROOT / "skills" / "capture-screenshot" / "SKILL.md").read_text(
            encoding="utf-8"
        )
        record = (ROOT / "skills" / "record-demo" / "SKILL.md").read_text(
            encoding="utf-8"
        )

        self.assertIn("takequill screenshot --window", screenshot)
        self.assertIn("takequill screenshot --screen", screenshot)
        self.assertIn("--output", screenshot)
        self.assertIn("--json", screenshot)
        self.assertIn("explicitly selected", screenshot)
        self.assertIn("takequill record --window", record)
        self.assertIn("takequill record --screen", record)
        self.assertIn("--duration-ms", record)
        self.assertIn("source_closed", record)
        self.assertIn("source_resized", record)
        self.assertIn("user_stopped", record)
        self.assertIn("record_ready", record)
        self.assertIn("record_progress", record)
        self.assertIn("explicitly selected", record)


if __name__ == "__main__":
    unittest.main()
