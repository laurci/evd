-- Groups are made of people, who can be in one before they pair a bracelet. Nobody could be an admin until now, so
-- everyone who is already in a group becomes one.
CREATE TABLE new_group_members (
    group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    attendee_id INTEGER NOT NULL REFERENCES attendees(id) ON DELETE CASCADE,
    -- GroupRole in evd.proto: 1 for a member, 2 for an admin.
    role INTEGER NOT NULL CHECK (role IN (1, 2)),
    joined_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (group_id, attendee_id)
);
INSERT INTO new_group_members (group_id, attendee_id, role)
SELECT DISTINCT group_id, attendee_id, 2
FROM group_members
JOIN groups ON groups.id = group_id
JOIN bracelets ON bracelets.id = bracelet_id AND bracelets.festival_id = groups.festival_id
WHERE attendee_id IS NOT NULL;
DROP TABLE group_members;
ALTER TABLE new_group_members RENAME TO group_members;
CREATE INDEX group_members_by_attendee ON group_members (attendee_id);

-- JPEGs, of a person or of a group. A new picture is a new row, so that an ID always stands for the same picture.
CREATE TABLE photos (
    id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
    attendee_id INTEGER UNIQUE REFERENCES attendees(id) ON DELETE CASCADE,
    group_id INTEGER UNIQUE REFERENCES groups(id) ON DELETE CASCADE,
    jpeg BLOB NOT NULL,
    CHECK ((attendee_id IS NULL) <> (group_id IS NULL))
);

-- What someone's QR code says while they show it.
CREATE TABLE attendee_codes (
    attendee_id INTEGER PRIMARY KEY REFERENCES attendees(id) ON DELETE CASCADE,
    code_hash BLOB NOT NULL UNIQUE,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE group_invites (
    code_hash BLOB PRIMARY KEY,
    group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX group_invites_by_group ON group_invites (group_id);
