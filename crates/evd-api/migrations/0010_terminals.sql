ALTER TABLE merchants ADD COLUMN link_code TEXT;
UPDATE merchants SET link_code = upper(hex(randomblob(4)));
CREATE UNIQUE INDEX merchants_link_code ON merchants (link_code);

CREATE TABLE terminals (
    token_hash BLOB PRIMARY KEY,
    merchant_id INTEGER NOT NULL REFERENCES merchants(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
