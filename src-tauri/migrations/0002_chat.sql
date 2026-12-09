CREATE TABLE sessions (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT REFERENCES projects(id) ON DELETE RESTRICT,
    title TEXT NOT NULL CHECK(length(title) BETWEEN 1 AND 120),
    locale TEXT NOT NULL CHECK(locale IN ('id', 'en')),
    backend TEXT NOT NULL DEFAULT 'builtin' CHECK(backend = 'builtin'),
    access_mode TEXT NOT NULL DEFAULT 'workspace' CHECK(access_mode IN ('read_only', 'workspace')),
    created_order INTEGER NOT NULL UNIQUE
);
CREATE INDEX sessions_project ON sessions(project_id, created_order DESC);
CREATE TABLE turns (
    id TEXT PRIMARY KEY NOT NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE RESTRICT,
    ordinal INTEGER NOT NULL CHECK(ordinal > 0),
    state TEXT NOT NULL CHECK(state IN ('running','completed','failed','cancelled','interrupted')),
    user_text TEXT NOT NULL CHECK(length(CAST(user_text AS BLOB)) BETWEEN 1 AND 65536),
    assistant_text TEXT NOT NULL DEFAULT '' CHECK(length(CAST(assistant_text AS BLOB)) <= 262144),
    error_code TEXT CHECK(error_code IN ('provider_unavailable','provider_auth','provider_rate_limit','provider_io','provider_protocol','timeout','cancelled','output_limit','interrupted')),
    UNIQUE(session_id, ordinal),
    CHECK((state IN ('running','completed') AND error_code IS NULL)
        OR (state = 'cancelled' AND error_code = 'cancelled')
        OR (state = 'interrupted' AND error_code = 'interrupted')
        OR (state = 'failed' AND error_code IS NOT NULL))
);
CREATE UNIQUE INDEX one_running_turn ON turns(session_id) WHERE state = 'running';
PRAGMA user_version = 2;
