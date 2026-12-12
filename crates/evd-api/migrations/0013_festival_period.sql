-- When the festival takes place, in seconds since 1970. Both or neither.
ALTER TABLE festivals ADD COLUMN starts_at INTEGER;
ALTER TABLE festivals ADD COLUMN ends_at INTEGER
    CHECK ((starts_at IS NULL) = (ends_at IS NULL) AND (starts_at IS NULL OR starts_at < ends_at));
