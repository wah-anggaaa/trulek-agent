"""Activity production SQL/ACL checks, not Rust command or WebView execution."""
import json
import sqlite3
import tempfile
import unittest
from pathlib import Path

from test_chat_sql import ROOT, migrate

KEY = "activity.history"


def activity_sql(name):
    return (ROOT / "src/activity/sql" / f"{name}.sql").read_text()


class ActivitySqlTests(unittest.TestCase):
    def test_production_queries_persist_and_clear_only_operation_history(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "state.db"
            db = sqlite3.connect(path)
            try:
                migrate(db)
                db.execute("INSERT INTO preferences VALUES ('locale', 'en')")
                rows = [{"id": "00000000-0000-4000-8000-000000000001", "timeMs": 123,
                         "operation": "readText", "ok": True}]
                db.execute(activity_sql("write"), (KEY, json.dumps(rows)))
                db.commit()
            finally:
                db.close()
            db = sqlite3.connect(path)
            try:
                loaded = json.loads(db.execute(activity_sql("read"), (KEY,)).fetchone()[0])
                self.assertEqual(loaded, rows)
                # Upsert replaces the bounded snapshot; it does not create duplicate preferences.
                db.execute(activity_sql("write"), (KEY, "[]"))
                self.assertEqual(db.execute("SELECT COUNT(*) FROM preferences WHERE key=?", (KEY,)).fetchone()[0], 1)
                db.execute(activity_sql("clear"), (KEY,))
                self.assertIsNone(db.execute(activity_sql("read"), (KEY,)).fetchone())
                self.assertEqual(db.execute("SELECT value FROM preferences WHERE key='locale'").fetchone()[0], "en")
                self.assertEqual(db.execute("PRAGMA user_version").fetchone()[0], 3)
            finally:
                db.close()

    def test_activity_permission_is_main_only_and_has_no_renderer_append_command(self):
        cap = json.loads((ROOT / "capabilities/main.json").read_text())
        self.assertEqual(cap["windows"], ["main"])
        self.assertNotIn("remote", cap)
        self.assertIn("activity-history", cap["permissions"])
        acl = (ROOT / "permissions/workspace.toml").read_text()
        section = next(part for part in acl.split("[[permission]]") if 'identifier = "activity-history"' in part)
        self.assertIn('commands.allow = ["get_activity", "clear_activity"]', section)
        self.assertNotIn("append", section.split("commands.allow", 1)[1])
        manifest = (ROOT / "build.rs").read_text()
        native = (ROOT / "src/desktop.rs").read_text()
        for command in ["get_activity", "clear_activity"]:
            self.assertIn(f'"{command}"', manifest)
            self.assertIn(f"async fn {command}(", native)
            self.assertIn(f"            {command},", native)


if __name__ == "__main__":
    unittest.main()
