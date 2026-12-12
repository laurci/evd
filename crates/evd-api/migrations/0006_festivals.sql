CREATE TABLE festivals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL
);

-- The API names this one after EVD_FESTIVAL_NAME on every start.
INSERT INTO festivals (id, name) VALUES (1, 'Mountain Please');

ALTER TABLE places ADD COLUMN festival_id INTEGER REFERENCES festivals(id);
UPDATE places SET festival_id = 1;

CREATE TABLE festival_maps (
    festival_id INTEGER PRIMARY KEY REFERENCES festivals(id),
    image BLOB NOT NULL
);

INSERT INTO festival_maps (festival_id, image) SELECT id, image FROM festival_map;

DROP TABLE festival_map;
