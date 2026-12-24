CREATE TABLE project (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    revision INTEGER NOT NULL DEFAULT 0,
    cursor INTEGER NOT NULL DEFAULT 0,
    timeline TEXT NOT NULL
) STRICT;

CREATE TABLE history_step (
    project_id TEXT NOT NULL REFERENCES project (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    origin TEXT NOT NULL,
    forward TEXT NOT NULL,
    backward TEXT NOT NULL,
    PRIMARY KEY (project_id, position)
) STRICT;

CREATE TABLE asset (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL,
    content_hash TEXT NOT NULL UNIQUE,
    info TEXT NOT NULL
) STRICT;

CREATE TABLE project_asset (
    project_id TEXT NOT NULL REFERENCES project (id) ON DELETE CASCADE,
    asset_id TEXT NOT NULL REFERENCES asset (id),
    PRIMARY KEY (project_id, asset_id)
) STRICT;

CREATE TABLE analysis (
    asset_id TEXT PRIMARY KEY REFERENCES asset (id) ON DELETE CASCADE,
    result TEXT NOT NULL
) STRICT;

CREATE TABLE setting (
    name TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

CREATE TABLE ai_draft (
    id INTEGER PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES project (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    record TEXT NOT NULL
) STRICT;
