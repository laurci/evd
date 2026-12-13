ALTER TABLE items ADD COLUMN crew_note TEXT;

CREATE TABLE announcements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    merchant_id INTEGER NOT NULL REFERENCES merchants(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    sent_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX announcements_by_merchant ON announcements (merchant_id, sent_at);
