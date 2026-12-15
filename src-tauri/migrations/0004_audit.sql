CREATE TABLE audit_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    time_ms INTEGER NOT NULL CHECK (time_ms > 0),
    actor TEXT NOT NULL CHECK (actor IN ('user', 'agent')),
    action TEXT NOT NULL CHECK (action IN ('command', 'write', 'read', 'approval')),
    target TEXT NOT NULL,
    decision TEXT NOT NULL CHECK (decision IN ('allow', 'ask', 'deny')),
    rule_id TEXT,
    ok INTEGER NOT NULL CHECK (ok IN (0, 1))
);
PRAGMA user_version = 4;
