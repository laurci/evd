-- Top-ups are paid in the app now. The web pages that were left open are of no use to it.
DELETE FROM top_ups WHERE paid_at IS NULL;
ALTER TABLE top_ups RENAME COLUMN checkout_id TO payment_id;
