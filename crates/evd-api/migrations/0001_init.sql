CREATE TABLE places (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    kind INTEGER NOT NULL,
    lat REAL NOT NULL,
    lon REAL NOT NULL
);

CREATE TABLE bracelets (
    id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    birth_year INTEGER,
    gender INTEGER NOT NULL DEFAULT 0,
    country TEXT NOT NULL DEFAULT '',
    battery_pct INTEGER NOT NULL DEFAULT 0,
    paired_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE groups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL
);

CREATE TABLE group_members (
    group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    bracelet_id TEXT NOT NULL REFERENCES bracelets(id) ON DELETE CASCADE,
    PRIMARY KEY (group_id, bracelet_id)
);

CREATE TABLE merchants (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    place_id INTEGER REFERENCES places(id)
);

CREATE TABLE items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    merchant_id INTEGER NOT NULL REFERENCES merchants(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    price_cents INTEGER NOT NULL
);

CREATE TABLE charges (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    merchant_id INTEGER NOT NULL REFERENCES merchants(id),
    amount_cents INTEGER NOT NULL,
    status INTEGER NOT NULL DEFAULT 0,
    bracelet_id TEXT REFERENCES bracelets(id),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
