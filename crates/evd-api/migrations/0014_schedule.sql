-- Times are in seconds since 1970. A performance has no stage after its stage was deleted from the map.
CREATE TABLE performances (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    festival_id INTEGER NOT NULL REFERENCES festivals(id) ON DELETE CASCADE,
    artist TEXT NOT NULL,
    place_id INTEGER REFERENCES places(id) ON DELETE SET NULL,
    starts_at INTEGER NOT NULL,
    ends_at INTEGER NOT NULL CHECK (starts_at < ends_at)
);
CREATE INDEX performances_by_festival ON performances (festival_id, starts_at);

CREATE TABLE interests (
    attendee_id INTEGER NOT NULL REFERENCES attendees(id) ON DELETE CASCADE,
    performance_id INTEGER NOT NULL REFERENCES performances(id) ON DELETE CASCADE,
    remind_minutes_before INTEGER NOT NULL,
    -- When their bracelet confirmed the reminder.
    reminded_at TEXT,
    PRIMARY KEY (attendee_id, performance_id)
);
CREATE INDEX interests_by_performance ON interests (performance_id);
