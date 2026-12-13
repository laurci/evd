use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use clickhouse::{Client, Row};
use evd_protocol::{BasestationId, BraceletId, MessageId};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::config::ClickhouseConfig;
use crate::festivals::FestivalId;
use crate::history::{BraceletVisits, HeardMinute, Path, SimulatedHistory, Visit, visits};
use crate::locate::Seen;

fn festival_column(festival: Option<FestivalId>) -> u32 {
    festival.map_or(0, |FestivalId(id)| id)
}

#[derive(Row, Serialize)]
pub struct Sighting {
    bracelet: String,
    place_id: u16,
    festival_id: u32,
    rssi: i8,
}

impl Sighting {
    pub fn new(bracelet: BraceletId, station: BasestationId, festival: Option<FestivalId>, rssi: i8) -> Self {
        Self { bracelet: bracelet.to_string(), place_id: station.0, festival_id: festival_column(festival), rssi }
    }
}

#[derive(Clone, Copy)]
pub enum DeviceEventKind {
    Delivered(MessageId),
    FindFriend,
    Blackjack(Score),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Score {
    pub won: u16,
    pub played: u16,
}

impl Score {
    const fn packed(self) -> u32 {
        ((self.won as u32) << 16) | self.played as u32
    }

    const fn unpacked(packed: u32) -> Self {
        Self { won: (packed >> 16) as u16, played: packed as u16 }
    }
}

impl DeviceEventKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Delivered(_) => "delivered",
            Self::FindFriend => "find_friend",
            Self::Blackjack(_) => "blackjack",
        }
    }

    const fn message_id(self) -> u32 {
        match self {
            Self::Delivered(MessageId(id)) => id,
            Self::FindFriend => 0,
            Self::Blackjack(score) => score.packed(),
        }
    }
}

#[derive(Row, Serialize)]
pub struct DeviceEvent {
    bracelet: String,
    place_id: u16,
    festival_id: u32,
    kind: &'static str,
    message_id: u32,
}

impl DeviceEvent {
    pub fn new(
        bracelet: BraceletId,
        station: BasestationId,
        festival: Option<FestivalId>,
        kind: DeviceEventKind,
    ) -> Self {
        Self {
            bracelet: bracelet.to_string(),
            place_id: station.0,
            festival_id: festival_column(festival),
            kind: kind.as_str(),
            message_id: kind.message_id(),
        }
    }
}

enum Record {
    Sighting(Sighting),
    DeviceEvent(DeviceEvent),
}

#[derive(Row, Deserialize)]
struct MinuteRow {
    minute: u32,
    place_id: u16,
}

impl From<MinuteRow> for HeardMinute {
    fn from(MinuteRow { minute, place_id }: MinuteRow) -> Self {
        Self { start: from_unix(minute), nearest: BasestationId(place_id) }
    }
}

#[derive(Row, Deserialize)]
struct HistoryRow {
    bracelet: String,
    minutes: Vec<(u32, u16)>,
}

fn from_unix(seconds: u32) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds.into())
}

fn to_unix(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[derive(Row, Deserialize)]
struct PathRow {
    bracelet: String,
    stations: Vec<u16>,
}

#[derive(Row, Deserialize)]
struct ScoreRow {
    bracelet: String,
    packed: u32,
}

#[derive(Row, Deserialize)]
struct SeenRow {
    bracelet: String,
    place: u16,
    seen_at: u32,
}

pub struct Clickhouse {
    client: Client,
    records: mpsc::Sender<Record>,
}

#[derive(Clone)]
pub enum Analytics {
    Clickhouse(Arc<Clickhouse>),
    Simulated(SimulatedHistory),
}

const FLUSH_EVERY: Duration = Duration::from_secs(1);
const RETRY_EVERY: Duration = Duration::from_secs(5);
const MAX_BATCH: usize = 10_000;
const ADD_FESTIVALS: [&str; 2] = [
    "ALTER TABLE sightings ADD COLUMN IF NOT EXISTS festival_id UInt32 AFTER place_id",
    "ALTER TABLE device_events ADD COLUMN IF NOT EXISTS festival_id UInt32 AFTER place_id",
];

impl Analytics {
    pub fn spawn(config: &ClickhouseConfig) -> Self {
        let client = Client::default()
            .with_url(&config.url)
            .with_user(&config.user)
            .with_password(&config.password)
            .with_database(&config.database);
        let (tx, rx) = mpsc::channel(MAX_BATCH);
        tokio::spawn(writer(client.clone(), rx));
        Self::Clickhouse(Arc::new(Clickhouse { client, records: tx }))
    }

    pub async fn visits(&self, festival: FestivalId, bracelet: BraceletId) -> clickhouse::error::Result<Vec<Visit>> {
        let now = SystemTime::now();
        match self {
            Self::Simulated(history) => Ok(history.at(festival).visits(bracelet, now)),
            Self::Clickhouse(clickhouse) => {
                let rows = clickhouse
                    .client
                    .query(
                        "SELECT toUnixTimestamp(heard_in) AS minute, argMax(place, loudness) AS place_id
                         FROM (
                             SELECT toStartOfMinute(at) AS heard_in, place_id AS place, avg(rssi) AS loudness
                             FROM sightings WHERE festival_id = ? AND bracelet = ? GROUP BY heard_in, place
                         )
                         GROUP BY heard_in ORDER BY heard_in",
                    )
                    .bind(festival.0)
                    .bind(bracelet.to_string())
                    .fetch_all::<MinuteRow>()
                    .await?;
                Ok(visits(rows.into_iter().map(HeardMinute::from), now))
            }
        }
    }

    pub async fn last_seen(
        &self,
        festival: FestivalId,
        bracelets: &[BraceletId],
    ) -> clickhouse::error::Result<Vec<(BraceletId, Seen)>> {
        match self {
            Self::Simulated(history) => {
                let history = history.at(festival);
                let now = SystemTime::now();
                let last = |bracelet| history.visits(bracelet, now).pop();
                let seen = |visit: Visit| Seen { station: visit.station, at: visit.left_at };
                Ok(bracelets.iter().filter_map(|&bracelet| Some((bracelet, seen(last(bracelet)?)))).collect())
            }
            Self::Clickhouse(clickhouse) => {
                let rows = clickhouse
                    .client
                    .query(
                        "SELECT bracelet, argMax(place_id, (toStartOfMinute(at), rssi)) AS place,
                                toUnixTimestamp(max(at)) AS seen_at
                         FROM sightings WHERE festival_id = ? AND bracelet IN ? GROUP BY bracelet",
                    )
                    .bind(festival.0)
                    .bind(bracelets.iter().map(ToString::to_string).collect::<Vec<_>>())
                    .fetch_all::<SeenRow>()
                    .await?;
                let seen = |SeenRow { bracelet, place, seen_at }| {
                    Some((bracelet.parse().ok()?, Seen { station: BasestationId(place), at: from_unix(seen_at) }))
                };
                Ok(rows.into_iter().filter_map(seen).collect())
            }
        }
    }

    pub async fn paths(&self, festival: FestivalId) -> clickhouse::error::Result<Vec<Path>> {
        match self {
            Self::Simulated(history) => Ok(history.at(festival).paths()),
            Self::Clickhouse(clickhouse) => {
                let rows = clickhouse
                    .client
                    .query(
                        "SELECT bracelet, arrayCompact(arraySort(groupArray((heard_in, nearest))).2) AS stations
                         FROM (
                             SELECT bracelet, heard_in, argMax(place, loudness) AS nearest
                             FROM (
                                 SELECT bracelet, toStartOfMinute(at) AS heard_in, place_id AS place,
                                        avg(rssi) AS loudness
                                 FROM sightings WHERE festival_id = ? GROUP BY bracelet, heard_in, place
                             )
                             GROUP BY bracelet, heard_in
                         )
                         GROUP BY bracelet ORDER BY bracelet",
                    )
                    .bind(festival.0)
                    .fetch_all::<PathRow>()
                    .await?;
                let path = |row: PathRow| {
                    let bracelet = row.bracelet.parse().ok()?;
                    Some(Path { bracelet, stations: row.stations.into_iter().map(BasestationId).collect() })
                };
                Ok(rows.into_iter().filter_map(path).collect())
            }
        }
    }

    pub async fn history(
        &self,
        festival: FestivalId,
        time: Range<SystemTime>,
    ) -> clickhouse::error::Result<Vec<BraceletVisits>> {
        let now = SystemTime::now();
        match self {
            Self::Simulated(history) => Ok(history.at(festival).during(&time, now)),
            Self::Clickhouse(clickhouse) => {
                let rows = clickhouse
                    .client
                    .query(
                        "SELECT bracelet, arraySort(groupArray((toUnixTimestamp(heard_in), nearest))) AS minutes
                         FROM (
                             SELECT bracelet, heard_in, argMax(place, loudness) AS nearest
                             FROM (
                                 SELECT bracelet, toStartOfMinute(at) AS heard_in, place_id AS place,
                                        avg(rssi) AS loudness
                                 FROM sightings
                                 WHERE festival_id = ? AND at >= toDateTime(?) AND at < toDateTime(?)
                                 GROUP BY bracelet, heard_in, place
                             )
                             GROUP BY bracelet, heard_in
                         )
                         GROUP BY bracelet ORDER BY bracelet",
                    )
                    .bind(festival.0)
                    .bind(to_unix(time.start))
                    .bind(to_unix(time.end))
                    .fetch_all::<HistoryRow>()
                    .await?;
                let history = |row: HistoryRow| {
                    let bracelet = row.bracelet.parse().ok()?;
                    let minutes = row.minutes.into_iter().map(|(minute, place_id)| MinuteRow { minute, place_id });
                    Some(BraceletVisits { bracelet, visits: visits(minutes.map(HeardMinute::from), now) })
                };
                Ok(rows.into_iter().filter_map(history).collect())
            }
        }
    }

    pub async fn quarter_hours(&self, festival: FestivalId) -> clickhouse::error::Result<Vec<SystemTime>> {
        match self {
            Self::Simulated(history) => Ok(history.at(festival).quarter_hours(SystemTime::now())),
            Self::Clickhouse(clickhouse) => {
                let starts = clickhouse
                    .client
                    .query(
                        "SELECT DISTINCT toUnixTimestamp(toStartOfFifteenMinutes(at)) AS start
                         FROM sightings WHERE festival_id = ? ORDER BY start",
                    )
                    .bind(festival.0)
                    .fetch_all::<u32>()
                    .await?;
                Ok(starts.into_iter().map(from_unix).collect())
            }
        }
    }

    pub fn score(&self, festival: FestivalId, bracelet: BraceletId, station: BasestationId, score: Score) {
        match self {
            Self::Simulated(history) => history.at(festival).score(bracelet, score),
            Self::Clickhouse(_) => {
                self.device_event(DeviceEvent::new(
                    bracelet,
                    station,
                    Some(festival),
                    DeviceEventKind::Blackjack(score),
                ));
            }
        }
    }

    pub async fn scores(
        &self,
        festival: FestivalId,
        bracelets: &[BraceletId],
    ) -> clickhouse::error::Result<Vec<(BraceletId, Score)>> {
        match self {
            Self::Simulated(history) => Ok(history.at(festival).scores(bracelets)),
            Self::Clickhouse(clickhouse) => {
                let rows = clickhouse
                    .client
                    .query(
                        "SELECT bracelet, argMax(message_id, at) AS packed FROM device_events
                         WHERE kind = 'blackjack' AND festival_id = ? AND bracelet IN ? GROUP BY bracelet",
                    )
                    .bind(festival.0)
                    .bind(bracelets.iter().map(ToString::to_string).collect::<Vec<_>>())
                    .fetch_all::<ScoreRow>()
                    .await?;
                Ok(rows
                    .into_iter()
                    .filter_map(|row| Some((row.bracelet.parse().ok()?, Score::unpacked(row.packed))))
                    .collect())
            }
        }
    }

    pub fn sighting(&self, row: Sighting) {
        self.record(Record::Sighting(row));
    }

    pub fn device_event(&self, row: DeviceEvent) {
        self.record(Record::DeviceEvent(row));
    }

    fn record(&self, record: Record) {
        match self {
            Self::Clickhouse(clickhouse) => {
                if clickhouse.records.try_send(record).is_err() {
                    tracing::warn!("analytics buffer full, dropping record");
                }
            }
            Self::Simulated(_) => {}
        }
    }
}

async fn add_festivals(client: &Client) -> clickhouse::error::Result<()> {
    for statement in ADD_FESTIVALS {
        client.query(statement).execute().await?;
    }
    Ok(())
}

async fn writer(client: Client, mut rx: mpsc::Receiver<Record>) {
    let mut buffer = Vec::with_capacity(MAX_BATCH);
    let mut tick = tokio::time::interval(FLUSH_EVERY);
    while let Err(error) = add_festivals(&client).await {
        tracing::warn!(%error, "clickhouse is not ready");
        tokio::time::sleep(RETRY_EVERY).await;
    }
    loop {
        tokio::select! {
            received = rx.recv_many(&mut buffer, MAX_BATCH) => if received == 0 { return },
            _ = tick.tick() => {}
        }
        if buffer.is_empty() {
            continue;
        }
        if let Err(error) = flush(&client, &mut buffer).await {
            tracing::warn!(%error, "clickhouse flush failed");
        }
        buffer.clear();
    }
}

async fn flush(client: &Client, records: &mut Vec<Record>) -> clickhouse::error::Result<()> {
    let mut sightings = Vec::new();
    let mut events = Vec::new();
    for record in records.drain(..) {
        match record {
            Record::Sighting(row) => sightings.push(row),
            Record::DeviceEvent(row) => events.push(row),
        }
    }
    if !sightings.is_empty() {
        let mut insert = client.insert::<Sighting>("sightings").await?;
        for row in &sightings {
            insert.write(row).await?;
        }
        insert.end().await?;
    }
    if !events.is_empty() {
        let mut insert = client.insert::<DeviceEvent>("device_events").await?;
        for row in &events {
            insert.write(row).await?;
        }
        insert.end().await?;
    }
    Ok(())
}
