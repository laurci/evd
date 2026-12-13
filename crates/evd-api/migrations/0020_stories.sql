-- In EVD_MEDIA_DIR, `file` is <32 hex digits>.jpg, .mp4 or .mov, and its cover <the same digits>-cover.jpg.
CREATE TABLE media (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    performance_id INTEGER NOT NULL REFERENCES performances(id) ON DELETE CASCADE,
    file TEXT NOT NULL UNIQUE
);
CREATE INDEX media_by_performance ON media (performance_id);

-- Who wore which bracelet, from when to when, in seconds since 1970. Unpairing deletes the bracelet, but not what its
-- wearer did with it. Until now only the last pairing is known.
CREATE TABLE worn (
    attendee_id INTEGER NOT NULL REFERENCES attendees(id) ON DELETE CASCADE,
    bracelet_id TEXT NOT NULL,
    starts_at INTEGER NOT NULL DEFAULT (unixepoch()),
    -- Unset while they wear it.
    ends_at INTEGER
);
CREATE INDEX worn_by_attendee ON worn (attendee_id);
INSERT INTO worn (attendee_id, bracelet_id, starts_at)
SELECT attendee_id, id, unixepoch(paired_at) FROM bracelets WHERE attendee_id IS NOT NULL;

CREATE TRIGGER bracelet_put_on AFTER INSERT ON bracelets WHEN NEW.attendee_id IS NOT NULL BEGIN
    INSERT INTO worn (attendee_id, bracelet_id) VALUES (NEW.attendee_id, NEW.id);
END;
CREATE TRIGGER bracelet_passed_on AFTER UPDATE OF attendee_id ON bracelets
WHEN NEW.attendee_id IS NOT OLD.attendee_id BEGIN
    UPDATE worn SET ends_at = unixepoch()
    WHERE attendee_id = OLD.attendee_id AND bracelet_id = OLD.id AND ends_at IS NULL;
    INSERT INTO worn (attendee_id, bracelet_id) SELECT NEW.attendee_id, NEW.id WHERE NEW.attendee_id IS NOT NULL;
END;
CREATE TRIGGER bracelet_taken_off AFTER DELETE ON bracelets BEGIN
    UPDATE worn SET ends_at = unixepoch()
    WHERE attendee_id = OLD.attendee_id AND bracelet_id = OLD.id AND ends_at IS NULL;
END;
