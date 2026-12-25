CREATE TABLE example (
    id TEXT PRIMARY KEY,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    record TEXT NOT NULL
) STRICT;
