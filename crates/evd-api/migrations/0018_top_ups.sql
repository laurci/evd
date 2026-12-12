CREATE TABLE top_ups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    attendee_id INTEGER REFERENCES attendees(id) ON DELETE SET NULL,
    checkout_id TEXT NOT NULL UNIQUE,
    amount_cents INTEGER NOT NULL CHECK (amount_cents > 0),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    -- NULL until Stripe says that the money arrived.
    paid_at TEXT
);

CREATE INDEX top_ups_by_attendee ON top_ups (attendee_id);

-- Payments from before top-ups, or while they are off, take nothing from the balance.
ALTER TABLE charges ADD COLUMN from_balance INTEGER NOT NULL DEFAULT 0;

-- Only approved charges (status 1) took money.
CREATE VIEW balances AS
SELECT id AS attendee_id,
    (SELECT COALESCE(SUM(amount_cents), 0) FROM top_ups
     WHERE top_ups.attendee_id = attendees.id AND paid_at IS NOT NULL)
    - (SELECT COALESCE(SUM(amount_cents), 0) FROM charges
       WHERE charges.attendee_id = attendees.id AND from_balance AND status = 1) AS cents
FROM attendees;
