-- What was in the basket, as it was called and priced then: the merchant can change or delete the item later.
CREATE TABLE charge_lines (
    charge_id INTEGER NOT NULL REFERENCES charges(id) ON DELETE CASCADE,
    item_id INTEGER NOT NULL,
    name TEXT NOT NULL,
    price_cents INTEGER NOT NULL,
    quantity INTEGER NOT NULL,
    PRIMARY KEY (charge_id, item_id)
);
