"""Offline rehearsal of documented SQLite backup/restore with temporary data.

Uses production SQL but NOT the Rust storage layer, OS credential vault,
installed application, or native startup/recovery. No real app data is touched.
"""
from contextlib import closing
import shutil
import sqlite3
import tempfile
import unittest
from pathlib import Path

from test_chat_sql import migrate, sql


class DataRecoveryTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory(prefix="trulek-recovery-")
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.app = self.root / "app-data"
        self.app.mkdir(mode=0o700)
        self.workspace = self.root / "workspace"
        self.workspace.mkdir()
        (self.workspace / "keep.txt").write_text("workspace stays untouched", encoding="utf-8")
        self.database = self.app / "trulek.sqlite3"
        with closing(sqlite3.connect(self.database)) as db, db:
            migrate(db)
            db.execute("INSERT INTO projects VALUES ('p', 'Synthetic', ?, 1)", (str(self.workspace),))
            db.execute("INSERT INTO preferences VALUES ('locale', 'id')")
            db.execute(sql("create_session"), ("s", "p", "Synthetic chat", "id", "read_only"))
            db.execute(sql("begin_turn"), ("t1", "s", "Halo 🌿"))
            db.execute(sql("append_delta"), ("Jawaban sintetis", "t1"))
            db.execute(sql("finish_turn"), ("completed", None, "t1"))
            db.execute(sql("begin_turn"), ("t2", "s", "Unfinished request"))
            db.execute(sql("append_delta"), ("Partial output", "t2"))

    def assert_snapshot(self, path):
        db = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)
        try:
            self.assertEqual(db.execute("PRAGMA integrity_check").fetchone()[0], "ok")
            self.assertEqual(db.execute("PRAGMA user_version").fetchone()[0], 3)
            self.assertEqual(db.execute("SELECT value FROM preferences WHERE key='locale'").fetchone()[0], "id")
            self.assertEqual(db.execute("SELECT path FROM projects WHERE id='p'").fetchone()[0], str(self.workspace))
            self.assertEqual(db.execute("SELECT state,user_text,assistant_text FROM turns ORDER BY ordinal").fetchall(), [
                ("completed", "Halo 🌿", "Jawaban sintetis"),
                ("running", "Unfinished request", "Partial output"),
            ])
        finally:
            db.close()

    def test_closed_directory_backup_restores_original_snapshot_and_preserves_current_copy(self):
        backup = self.root / "backup"
        shutil.copytree(self.app, backup)
        self.assert_snapshot(backup / self.database.name)
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("UPDATE preferences SET value='en' WHERE key='locale'")
        # Keep the current data separate, then restore a complete set; never overlay WAL files.
        previous = self.root / "before-restore"
        self.app.rename(previous)
        shutil.copytree(backup, self.app)
        self.assert_snapshot(self.database)
        self.assert_snapshot(backup / self.database.name)
        db = sqlite3.connect(previous / self.database.name)
        try:
            self.assertEqual(db.execute("SELECT value FROM preferences WHERE key='locale'").fetchone()[0], "en")
        finally:
            db.close()
        self.assertEqual((self.workspace / "keep.txt").read_text(), "workspace stays untouched")
        self.assertEqual(sorted(p.name for p in backup.iterdir()), ["trulek.sqlite3"])

    def test_future_schema_copy_is_refused_by_sql_harness_without_repair_or_reset(self):
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("PRAGMA user_version=999")
        before = self.database.read_bytes()
        db = sqlite3.connect(self.database)
        try:
            with self.assertRaisesRegex(ValueError, "future schema"):
                migrate(db)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM turns").fetchone()[0], 2)
        finally:
            db.close()
        self.assertEqual(self.database.read_bytes(), before)

    def test_copy_of_closed_wal_database_contains_committed_history(self):
        db = sqlite3.connect(self.database)
        try:
            self.assertEqual(db.execute("PRAGMA journal_mode=WAL").fetchone()[0], "wal")
            db.execute("UPDATE preferences SET value='id' WHERE key='locale'")
            db.commit()
        finally:
            db.close()
        backup = self.root / "wal-backup"
        shutil.copytree(self.app, backup)
        self.assert_snapshot(backup / self.database.name)
        # Do not mistake persisted running state for native orphan recovery.
        self.assert_snapshot(self.database)


if __name__ == "__main__":
    unittest.main()
