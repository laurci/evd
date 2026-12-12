CREATE TABLE organizer_sessions (
    token_hash BLOB PRIMARY KEY,
    email TEXT NOT NULL,
    name TEXT NOT NULL,
    workspace TEXT,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
