"""Tests for installing the canonical portable skills into host project roots."""

from pathlib import Path
import json
import tempfile
import unittest

from scripts.package_agent_skills import HOST_SKILL_PATHS, install_skills


ROOT = Path(__file__).resolve().parents[1]
SKILLS = ROOT / "skills"


class AgentSkillPackagingTests(unittest.TestCase):
    def test_supported_hosts_map_to_documented_project_skill_roots(self):
        self.assertEqual(HOST_SKILL_PATHS["codex"], Path(".agents/skills"))
        self.assertEqual(HOST_SKILL_PATHS["claude"], Path(".claude/skills"))
        self.assertEqual(HOST_SKILL_PATHS["pi"], Path(".agents/skills"))
        self.assertEqual(HOST_SKILL_PATHS["omp"], Path(".omp/skills"))
        self.assertEqual(HOST_SKILL_PATHS["opencode"], Path(".opencode/skills"))
        self.assertEqual(HOST_SKILL_PATHS["agy"], Path(".agents/skills"))

    def test_install_copies_complete_canonical_collection_and_is_idempotent(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            project = Path(temp_dir)
            installed = install_skills("claude", project, SKILLS)
            self.assertEqual(installed, HOST_SKILL_PATHS["claude"])

            expected = sorted(path.relative_to(SKILLS) for path in SKILLS.rglob("*") if path.is_file())
            actual = sorted(path.relative_to(project / installed) for path in (project / installed).rglob("*") if path.is_file())
            self.assertEqual(actual, expected)
            for relative_path in expected:
                self.assertEqual((SKILLS / relative_path).read_bytes(), (project / installed / relative_path).read_bytes())

            self.assertEqual(install_skills("claude", project, SKILLS), installed)

    def test_conflicting_existing_skill_is_rejected_without_overwriting(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            project = Path(temp_dir)
            installed_root = project / HOST_SKILL_PATHS["codex"]
            conflicting = installed_root / "takequill-setup" / "SKILL.md"
            conflicting.parent.mkdir(parents=True)
            conflicting.write_text("user-owned content\n", encoding="utf-8")

            with self.assertRaisesRegex(FileExistsError, "different existing content"):
                install_skills("codex", project, SKILLS)

            self.assertEqual(conflicting.read_text(encoding="utf-8"), "user-owned content\n")
            self.assertFalse((installed_root / "plan-demo").exists())

    def test_codex_github_marketplace_points_at_the_repository_plugin(self):
        marketplace = json.loads((ROOT / ".agents/plugins/marketplace.json").read_text(encoding="utf-8"))
        self.assertEqual(marketplace["name"], "takequill")
        plugin = marketplace["plugins"][0]
        self.assertEqual(plugin["name"], "takequill")
        self.assertEqual(plugin["source"], {"source": "local", "path": "."})
        manifest = json.loads((ROOT / ".codex-plugin/plugin.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["name"], plugin["name"])


if __name__ == "__main__":
    unittest.main()
