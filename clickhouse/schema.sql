CREATE DATABASE IF NOT EXISTS evd;

CREATE TABLE IF NOT EXISTS evd.sightings
(
    at DateTime64(3) DEFAULT now64(3),
    bracelet String,
    place_id UInt16,
    -- 0 for a basestation that isn't at a festival.
    festival_id UInt32,
    rssi Int8
)
ENGINE = MergeTree
PARTITION BY toDate(at)
ORDER BY (bracelet, at)
TTL toDateTime(at) + INTERVAL 90 DAY;

CREATE TABLE IF NOT EXISTS evd.device_events
(
    at DateTime64(3) DEFAULT now64(3),
    bracelet String,
    place_id UInt16,
    -- 0 for a basestation that isn't at a festival.
    festival_id UInt32,
    kind LowCardinality(String),
    message_id UInt32
)
ENGINE = MergeTree
PARTITION BY toDate(at)
ORDER BY (kind, at);
