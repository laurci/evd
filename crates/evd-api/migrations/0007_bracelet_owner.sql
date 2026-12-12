ALTER TABLE bracelets ADD COLUMN attendee_id INTEGER REFERENCES attendees(id);
