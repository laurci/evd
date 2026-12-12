-- Until someone edits the first festival, it is named after EVD_FESTIVAL_NAME.
ALTER TABLE festivals ADD COLUMN edited_at TEXT;
