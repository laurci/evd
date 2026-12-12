CREATE TABLE map_image (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    image BLOB NOT NULL
);

INSERT INTO map_image (id, image) SELECT id, CAST(svg AS BLOB) FROM festival_map;

DROP TABLE festival_map;
ALTER TABLE map_image RENAME TO festival_map;
