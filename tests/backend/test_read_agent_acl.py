"""Source ACL wiring only, not WebView authorization or provider execution."""
import json
from pathlib import Path
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[2] / "src-tauri"


class ReadAgentAclTests(unittest.TestCase):
    def test_read_decision_has_a_narrow_main_only_permission(self):
        permissions = tomllib.loads((ROOT / "permissions/workspace.toml").read_text())
        permission = next(p for p in permissions["permission"]
                          if p["identifier"] == "project-read-approval")
        self.assertEqual(permission["commands"]["allow"], ["decide_project_read"])
        capabilities = [json.loads(path.read_text()) for path in (ROOT / "capabilities").glob("*.json")]
        users = [capability for capability in capabilities
                 if "project-read-approval" in capability.get("permissions", [])]
        self.assertEqual(len(users), 1)
        self.assertEqual(users[0]["windows"], ["main"])
        self.assertNotIn("remote", users[0])
        self.assertIn('"decide_project_read"', (ROOT / "build.rs").read_text())
        self.assertIn("            decide_project_read,", (ROOT / "src/desktop.rs").read_text())

    def test_review_decision_is_main_only_and_not_a_write_command(self):
        permissions = tomllib.loads((ROOT / "permissions/workspace.toml").read_text())
        permission = next(p for p in permissions["permission"] if p["identifier"] == "change-review")
        self.assertEqual(permission["commands"]["allow"], ["get_change_review", "decide_change_review"])
        capabilities = [json.loads(path.read_text()) for path in (ROOT / "capabilities").glob("*.json")]
        users = [c for c in capabilities if "change-review" in c.get("permissions", [])]
        self.assertEqual(len(users), 1)
        self.assertEqual(users[0]["windows"], ["main"])
        self.assertNotIn("remote", users[0])
        for command in permission["commands"]["allow"]:
            self.assertIn('"' + command + '"', (ROOT / "build.rs").read_text())
            self.assertIn("            " + command + ",", (ROOT / "src/desktop.rs").read_text())

    def test_preflight_has_separate_main_only_read_permission(self):
        permissions = tomllib.loads((ROOT / "permissions/workspace.toml").read_text())
        permission = next(p for p in permissions["permission"] if p["identifier"] == "change-preflight")
        self.assertEqual(permission["commands"]["allow"], ["preflight_change_review"])
        capabilities = [json.loads(path.read_text()) for path in (ROOT / "capabilities").glob("*.json")]
        users = [c for c in capabilities if "change-preflight" in c.get("permissions", [])]
        self.assertEqual(len(users), 1)
        self.assertEqual(users[0]["windows"], ["main"])
        self.assertNotIn("remote", users[0])
        self.assertIn('"preflight_change_review"', (ROOT / "build.rs").read_text())
        desktop = (ROOT / "src/desktop.rs").read_text()
        self.assertIn("            preflight_change_review,", desktop)
        body = desktop.split("async fn preflight_change_review(", 1)[1].split("#[tauri::command]", 1)[0]
        self.assertIn("filesystem_task(", body)
        self.assertIn("Arc::ptr_eq(&s.roots, &roots)", body)
