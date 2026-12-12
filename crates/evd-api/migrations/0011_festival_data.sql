-- no-transaction
-- Tables that others refer to can only be replaced while foreign keys are off, which has no effect in a transaction.
PRAGMA foreign_keys = OFF;
BEGIN;

-- What every festival shared now belongs to the one whose map has merchants on it, or else to the first one.
CREATE TEMP TABLE heir AS SELECT coalesce(
    (SELECT festival_id FROM merchants JOIN places ON places.id = place_id ORDER BY merchants.id LIMIT 1),
    (SELECT min(id) FROM festivals)
) AS id;

CREATE TABLE festival_apps (
    bundle_id TEXT PRIMARY KEY,
    festival_id INTEGER NOT NULL REFERENCES festivals(id)
);
INSERT INTO festival_apps (bundle_id, festival_id) SELECT 'sh.deadlock.mountainplease', id FROM heir;
INSERT INTO festival_apps (bundle_id, festival_id) SELECT 'sh.deadlock.mountainplease.dev', id FROM heir;

CREATE TABLE new_attendees (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    festival_id INTEGER NOT NULL REFERENCES festivals(id),
    apple_id TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (festival_id, apple_id)
);
INSERT INTO new_attendees (id, festival_id, apple_id, created_at)
SELECT attendees.id, heir.id, apple_id, created_at FROM attendees, heir;
DROP TABLE attendees;
ALTER TABLE new_attendees RENAME TO attendees;

CREATE TABLE new_bracelets (
    festival_id INTEGER NOT NULL REFERENCES festivals(id),
    id TEXT NOT NULL,
    display_name TEXT NOT NULL,
    birth_year INTEGER,
    gender INTEGER NOT NULL DEFAULT 0,
    country TEXT NOT NULL DEFAULT '',
    battery_pct INTEGER NOT NULL DEFAULT 0,
    paired_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    attendee_id INTEGER REFERENCES attendees(id),
    PRIMARY KEY (festival_id, id)
);
INSERT INTO new_bracelets
    (festival_id, id, display_name, birth_year, gender, country, battery_pct, paired_at, attendee_id)
SELECT heir.id, bracelets.id, display_name, birth_year, gender, country, battery_pct, paired_at, attendee_id
FROM bracelets, heir;
DROP TABLE bracelets;
ALTER TABLE new_bracelets RENAME TO bracelets;

CREATE TABLE new_groups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    festival_id INTEGER NOT NULL REFERENCES festivals(id),
    name TEXT NOT NULL
);
INSERT INTO new_groups (id, festival_id, name) SELECT groups.id, heir.id, name FROM groups, heir;
DROP TABLE groups;
ALTER TABLE new_groups RENAME TO groups;

-- The bracelet is one of the group's festival.
CREATE TABLE new_group_members (
    group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    bracelet_id TEXT NOT NULL,
    PRIMARY KEY (group_id, bracelet_id)
);
INSERT INTO new_group_members (group_id, bracelet_id) SELECT group_id, bracelet_id FROM group_members;
DROP TABLE group_members;
ALTER TABLE new_group_members RENAME TO group_members;

CREATE TABLE new_merchants (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    festival_id INTEGER NOT NULL REFERENCES festivals(id),
    name TEXT NOT NULL,
    place_id INTEGER REFERENCES places(id),
    link_code TEXT
);
INSERT INTO new_merchants (id, festival_id, name, place_id, link_code)
SELECT merchants.id, coalesce(places.festival_id, heir.id), merchants.name, place_id, link_code
FROM merchants LEFT JOIN places ON places.id = place_id, heir;
DROP TABLE merchants;
ALTER TABLE new_merchants RENAME TO merchants;
CREATE UNIQUE INDEX merchants_link_code ON merchants (link_code);

-- The bracelet is one of the merchant's festival.
CREATE TABLE new_charges (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    merchant_id INTEGER NOT NULL REFERENCES merchants(id) ON DELETE CASCADE,
    amount_cents INTEGER NOT NULL,
    status INTEGER NOT NULL DEFAULT 0,
    bracelet_id TEXT,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
INSERT INTO new_charges (id, merchant_id, amount_cents, status, bracelet_id, created_at)
SELECT id, merchant_id, amount_cents, status, bracelet_id, created_at FROM charges;
DROP TABLE charges;
ALTER TABLE new_charges RENAME TO charges;

DROP TABLE heir;
COMMIT;
PRAGMA foreign_keys = ON;
