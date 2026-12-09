"""Execute production migration/query SQL against real SQLite (not a Python backend).

This verifies SQL constraints/transactions only, NOT Rust logic, IPC or native I/O.
Rust mock-provider tests are in src-tauri/tests/chat.rs and require Cargo.
"""
import sqlite3
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2] / "src-tauri"

def sql(name):
    return (ROOT / "src/chat/sql" / f"{name}.sql").read_text()

def script(conn, source):
    # Unlike executescript(), do not implicitly commit an in-progress migration.
    statement = ""
    for line in source.splitlines(keepends=True):
        statement += line
        if sqlite3.complete_statement(statement):
            conn.execute(statement)
            statement = ""
    if statement.strip():
        raise ValueError("incomplete migration")

def migrate(conn):
    version = conn.execute("PRAGMA user_version").fetchone()[0]
    if version > 3:
        raise ValueError("future schema")
    conn.execute("PRAGMA foreign_keys=ON")
    with conn:
        conn.execute("BEGIN IMMEDIATE")
        if version == 0:
            script(conn, (ROOT / "migrations/0001_initial.sql").read_text())
        if version < 2:
            script(conn, (ROOT / "migrations/0002_chat.sql").read_text())
        if version < 3:
            script(conn, (ROOT / "migrations/0003_turn_state_integrity.sql").read_text())

class ChatSqlTests(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        migrate(self.db)
        self.addCleanup(self.db.close)
        self.session("s1")

    def session(self, key, project=None, locale="id", mode="workspace"):
        self.db.execute(sql("create_session"), (key, project, "Chat", locale, mode))
        self.db.commit()

    def turn(self, key, session="s1", text="Halo"):
        self.db.execute(sql("begin_turn"), (key, session, text))

    def finish(self, key, state="completed", code=None):
        return self.db.execute(sql("finish_turn"), (state, code, key)).rowcount

    def test_fresh_schema_and_foreign_keys(self):
        self.assertEqual(self.db.execute("PRAGMA user_version").fetchone()[0], 3)
        self.assertEqual(self.db.execute("PRAGMA foreign_keys").fetchone()[0], 1)

    def test_upgrade_preserves_v1_preferences_and_projects(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        script(db, (ROOT / "migrations/0001_initial.sql").read_text())
        db.execute("INSERT INTO projects VALUES ('p','Project','/synthetic/project',1)")
        db.execute("INSERT INTO preferences VALUES ('locale','en')")
        db.commit()
        migrate(db)
        self.assertEqual(db.execute("SELECT path FROM projects").fetchone()[0], "/synthetic/project")
        self.assertEqual(db.execute("SELECT value FROM preferences").fetchone()[0], "en")

    def test_future_schema_not_reset(self):
        self.db.execute("PRAGMA user_version=999")
        with self.assertRaises(ValueError):
            migrate(self.db)
        self.assertEqual(self.db.execute("PRAGMA user_version").fetchone()[0], 999)
        self.assertEqual(self.db.execute("SELECT id FROM sessions").fetchone()[0], "s1")

    def test_failed_migration_rolls_back_schema_and_version(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        script(db, (ROOT / "migrations/0001_initial.sql").read_text())
        db.commit()
        with self.assertRaises(sqlite3.OperationalError):
            with db:
                db.execute("BEGIN IMMEDIATE")
                script(db, (ROOT / "migrations/0002_chat.sql").read_text())
                db.execute("INSERT INTO missing_table VALUES (1)")
        self.assertEqual(db.execute("PRAGMA user_version").fetchone()[0], 1)
        self.assertIsNone(db.execute("SELECT name FROM sqlite_master WHERE name='sessions'").fetchone())

    def test_unknown_project_and_session_are_rejected(self):
        with self.assertRaises(sqlite3.IntegrityError):
            self.session("bad", project="unapproved")
        with self.assertRaises(sqlite3.IntegrityError):
            self.turn("bad", session="unknown")

    def test_modes_and_locale_are_constrained(self):
        for locale, mode in [("xx", "workspace"), ("id", "full_host"), ("en", "unknown")]:
            with self.subTest(locale=locale, mode=mode), self.assertRaises(sqlite3.IntegrityError):
                self.session("bad", locale=locale, mode=mode)

    def test_parallel_turns_for_same_session_rejected(self):
        self.turn("t1")
        with self.assertRaises(sqlite3.IntegrityError):
            self.turn("t2")
        self.assertEqual(self.finish("t1"), 1)
        self.turn("t2")
        self.assertEqual(self.db.execute("SELECT ordinal FROM turns WHERE id='t2'").fetchone()[0], 2)

    def test_other_session_can_run_independently(self):
        self.session("s2")
        self.turn("t1")
        self.turn("t2", session="s2")
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM turns WHERE state='running'").fetchone()[0], 2)

    def test_utf8_input_is_byte_bounded(self):
        for text in ["", "é" * 32769, "a" * 65537]:
            with self.subTest(size=len(text)), self.assertRaises(sqlite3.IntegrityError):
                self.turn("bad", text=text)
        self.turn("valid", text="é" * 32768)

    def test_delta_order_unicode_and_output_byte_limit(self):
        self.turn("t1")
        self.assertEqual(self.db.execute(sql("append_delta"), ("Halo ", "t1")).rowcount, 1)
        self.assertEqual(self.db.execute(sql("append_delta"), ("世界", "t1")).rowcount, 1)
        self.assertEqual(self.db.execute("SELECT assistant_text FROM turns").fetchone()[0], "Halo 世界")
        self.assertEqual(self.db.execute(sql("append_delta"), ("é" * 131072, "t1")).rowcount, 0)
        self.assertEqual(self.db.execute("SELECT assistant_text FROM turns").fetchone()[0], "Halo 世界")

    def test_no_delta_after_terminal_state(self):
        self.turn("t1")
        self.finish("t1", "cancelled", "cancelled")
        self.assertEqual(self.db.execute(sql("append_delta"), ("late", "t1")).rowcount, 0)
        self.assertEqual(self.finish("t1"), 0)

    def test_error_categories_only_and_state_consistency(self):
        self.turn("t1")
        for state, code in [("failed", "raw-secret"), ("completed", "timeout"), ("running", "timeout"), ("cancelled", "provider_io"), ("failed", None), ("cancelled", None), ("interrupted", None)]:
            with self.subTest(state=state, code=code), self.assertRaises(sqlite3.IntegrityError):
                self.finish("t1", state, code)
        self.assertEqual(self.finish("t1", "failed", "provider_auth"), 1)

    def test_context_filters_failed_partial_and_other_sessions(self):
        self.session("s2")
        for key, session, state, code in [("t1", "s1", "completed", None), ("t2", "s1", "failed", "provider_io"), ("t3", "s2", "completed", None)]:
            self.turn(key, session=session, text=key)
            self.db.execute(sql("append_delta"), (f"answer-{key}", key))
            self.finish(key, state, code)
        self.assertEqual(self.db.execute(sql("context"), ("s1",)).fetchall(), [("t1", "answer-t1")])

    def test_context_query_is_bounded_recent_first(self):
        for index in range(45):
            self.turn(str(index), text=f"text-{index}")
            self.finish(str(index))
        rows = self.db.execute(sql("context"), ("s1",)).fetchall()
        self.assertEqual(len(rows), 40)
        self.assertEqual(rows[0][0], "text-44")
        self.assertEqual(rows[-1][0], "text-5")

    def test_sql_parameters_do_not_execute_user_content(self):
        text = "'); DROP TABLE sessions; -- <script>not HTML</script>"
        self.turn("t1", text=text)
        self.assertEqual(self.db.execute("SELECT user_text FROM turns").fetchone()[0], text)
        self.assertEqual(self.db.execute("SELECT count(*) FROM sessions").fetchone()[0], 1)

    def test_recent_pruning_keeps_session_project_identity(self):
        self.db.execute("INSERT INTO projects VALUES ('kept','Kept','/fixture/kept',1)")
        self.session("project-session", project="kept")
        for index in range(25):
            self.db.execute("INSERT INTO projects VALUES (?,?,?,?)", (f"p{index}", "Project", f"/fixture/{index}", index + 2))
        self.db.execute(sql("retain_recent_projects"))
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM projects").fetchone()[0], 21)
        self.assertEqual(self.db.execute("SELECT project_id FROM sessions WHERE id='project-session'").fetchone()[0], "kept")
        self.assertIsNone(self.db.execute("SELECT id FROM projects WHERE id='p0'").fetchone())
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("DELETE FROM projects WHERE id='kept'")

    def test_backend_and_title_constraints(self):
        for title, backend in [("", "builtin"), ("a" * 121, "builtin"), ("Chat", "opencode")]:
            with self.subTest(title_size=len(title), backend=backend), self.assertRaises(sqlite3.IntegrityError):
                self.db.execute("INSERT INTO sessions VALUES ('bad',NULL,?,'id',?,'workspace',2)", (title, backend))

    def test_two_connections_reject_overlap_without_extra_user_message(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "shared.db"
            first = sqlite3.connect(path)
            second = sqlite3.connect(path)
            try:
                migrate(first)
                migrate(second)
                first.execute(sql("create_session"), ("a", None, "A", "id", "workspace"))
                first.execute(sql("create_session"), ("b", None, "B", "id", "workspace"))
                first.execute(sql("begin_turn"), ("one", "a", "accepted"))
                first.commit()
                with self.assertRaises(sqlite3.IntegrityError):
                    second.execute(sql("begin_turn"), ("rejected", "a", "do not store"))
                second.rollback()
                second.execute(sql("begin_turn"), ("other", "b", "independent"))
                second.execute(sql("append_delta"), ("ok", "other"))
                second.execute(sql("finish_turn"), ("completed", None, "other"))
                second.commit()
                self.assertEqual(first.execute("SELECT user_text FROM turns WHERE session_id='a'").fetchall(), [("accepted",)])
                self.assertEqual(first.execute("SELECT state FROM turns WHERE id='other'").fetchone()[0], "completed")
            finally:
                second.close()
                first.close()

    def test_worker_cleanup_is_id_scoped_and_late_cleanup_does_not_touch_new_turn(self):
        self.session("s2")
        self.turn("old")
        self.turn("other", session="s2")
        self.assertEqual(self.finish("old", "interrupted", "interrupted"), 1)
        self.turn("new")
        self.assertEqual(self.finish("old", "interrupted", "interrupted"), 0)
        states = dict(self.db.execute("SELECT id,state FROM turns"))
        self.assertEqual(states, {"old": "interrupted", "other": "running", "new": "running"})

    def test_failed_interruption_keeps_durable_guard_until_explicit_targeted_cleanup(self):
        self.session("other")
        self.turn("stuck")
        self.db.commit()
        self.db.execute("CREATE TRIGGER reject_interrupt BEFORE UPDATE OF state ON turns WHEN NEW.state='interrupted' BEGIN SELECT RAISE(ABORT,'synthetic'); END;")
        with self.assertRaises(sqlite3.IntegrityError):
            self.finish("stuck", "interrupted", "interrupted")
        self.db.rollback()
        with self.assertRaises(sqlite3.IntegrityError):
            self.turn("unsafe_retry")
        self.db.rollback()
        self.turn("independent", session="other")
        self.assertEqual(self.finish("independent"), 1)
        self.db.commit()
        self.assertEqual(self.db.execute("SELECT state FROM turns WHERE id='stuck'").fetchone()[0], "running")
        self.db.execute("DROP TRIGGER reject_interrupt")
        self.assertEqual(self.finish("stuck", "interrupted", "interrupted"), 1)
        self.turn("next")
        self.assertEqual(self.db.execute("SELECT user_text FROM turns WHERE id='unsafe_retry'").fetchall(), [])

    def test_partial_turn_survives_reopen_without_silent_recovery(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "chat.db"
            db = sqlite3.connect(path)
            migrate(db)
            db.execute(sql("create_session"), ("s", None, "Chat", "id", "workspace"))
            db.execute(sql("begin_turn"), ("t", "s", "user"))
            db.execute(sql("append_delta"), ("partial", "t"))
            db.commit()
            db.close()
            db = sqlite3.connect(path)
            try:
                migrate(db)
                self.assertEqual(db.execute("SELECT state,assistant_text FROM turns").fetchone(), ("running", "partial"))
            finally:
                db.close()


    def test_v2_upgrade_preserves_valid_rows_guards_and_reopen(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.execute("PRAGMA foreign_keys=ON")
        script(db, (ROOT / "migrations/0001_initial.sql").read_text())
        script(db, (ROOT / "migrations/0002_chat.sql").read_text())
        db.execute("INSERT INTO sessions VALUES ('s',NULL,'Audit','id','builtin','workspace',1)")
        db.execute("INSERT INTO turns VALUES ('done','s',1,'completed','hi','answer',NULL)")
        db.execute("INSERT INTO turns VALUES ('live','s',2,'running','next','partial',NULL)")
        db.commit()
        migrate(db)
        self.assertEqual(db.execute("PRAGMA user_version").fetchone()[0], 3)
        self.assertEqual(db.execute("SELECT state,assistant_text FROM turns ORDER BY ordinal").fetchall(), [("completed", "answer"), ("running", "partial")])
        for query in ["UPDATE turns SET state='cancelled' WHERE id='live'", "INSERT INTO turns VALUES ('extra','s',3,'running','hi','',NULL)", "INSERT INTO turns VALUES ('dup','s',1,'completed','hi','a',NULL)", "DELETE FROM sessions WHERE id='s'"]:
            with self.subTest(query=query), self.assertRaises(sqlite3.IntegrityError):
                db.execute(query)
        self.assertEqual(db.execute("PRAGMA foreign_key_check").fetchall(), [])
        db.commit()
        migrate(db)

    def test_v2_malformed_state_rolls_back_without_data_repair(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        script(db, (ROOT / "migrations/0001_initial.sql").read_text())
        script(db, (ROOT / "migrations/0002_chat.sql").read_text())
        db.execute("INSERT INTO sessions VALUES ('s',NULL,'Audit','id','builtin','workspace',1)")
        db.execute("INSERT INTO turns VALUES ('bad','s',1,'cancelled','hi','kept',NULL)")
        db.commit()
        with self.assertRaises(sqlite3.IntegrityError):
            migrate(db)
        self.assertEqual(db.execute("PRAGMA user_version").fetchone()[0], 2)
        self.assertEqual(db.execute("SELECT assistant_text FROM turns WHERE id='bad'").fetchone()[0], "kept")
        self.assertEqual(db.execute("SELECT COUNT(*) FROM sqlite_master WHERE name='turns_v2'").fetchone()[0], 0)

if __name__ == "__main__":
    unittest.main(verbosity=2)
