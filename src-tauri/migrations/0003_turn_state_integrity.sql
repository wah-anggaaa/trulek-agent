-- Preserve every valid row and both indexes; invalid legacy rows fail closed.
-- SQLite CHECK accepts NULL, so the state/code predicate must be explicitly TRUE.
ALTER TABLE turns RENAME TO turns_v2;
CREATE TABLE turns (
    id TEXT PRIMARY KEY NOT NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE RESTRICT,
    ordinal INTEGER NOT NULL CHECK(ordinal > 0),
    state TEXT NOT NULL CHECK(state IN ('running','completed','failed','cancelled','interrupted')),
    user_text TEXT NOT NULL CHECK(length(CAST(user_text AS BLOB)) BETWEEN 1 AND 65536),
    assistant_text TEXT NOT NULL DEFAULT '' CHECK(length(CAST(assistant_text AS BLOB)) <= 262144),
    error_code TEXT CHECK(error_code IN ('provider_unavailable','provider_auth','provider_rate_limit','provider_io','provider_protocol','timeout','cancelled','output_limit','interrupted')),
    UNIQUE(session_id, ordinal),
    CHECK(((state IN ('running','completed') AND error_code IS NULL)
        OR (state = 'cancelled' AND error_code = 'cancelled')
        OR (state = 'interrupted' AND error_code = 'interrupted')
        OR (state = 'failed' AND error_code IS NOT NULL)) IS TRUE)
);
INSERT INTO turns SELECT * FROM turns_v2;
DROP TABLE turns_v2;
CREATE UNIQUE INDEX one_running_turn ON turns(session_id) WHERE state = 'running';
PRAGMA user_version = 3;
