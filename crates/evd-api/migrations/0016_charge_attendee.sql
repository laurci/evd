-- Who paid. Unlike the bracelet it stays after unpairing, so people keep their payment history.
ALTER TABLE charges ADD COLUMN attendee_id INTEGER REFERENCES attendees(id) ON DELETE SET NULL;

UPDATE charges SET attendee_id = (
    SELECT bracelets.attendee_id FROM bracelets
    JOIN merchants ON merchants.festival_id = bracelets.festival_id
    WHERE bracelets.id = charges.bracelet_id AND merchants.id = charges.merchant_id
);

CREATE INDEX charges_by_attendee ON charges (attendee_id);
