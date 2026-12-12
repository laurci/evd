use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use clickhouse::{Client, Row};
use evd_protocol::{BasestationId, BraceletId, MessageId};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::config::ClickhouseConfig;
use crate::history::{BraceletVisits, HeardMinute, Path, SimulatedHistory, Visit, visits};

#[derive(Row, Serialize)]
pub struct Sighting {
    pub bracelet: String,
    pub place_id: u16,
    pub rssi: i8,
}

#[derive(Clone, Copy)]
pub enum DeviceEventKind {
    Delivered(MessageId),
    FindFriend,
}

impl DeviceEventKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Delivered(_) => "delivered",
            Self::FindFriend => "find_friend",
        }
    }

    const fn message_id(self) -> u32 {
        match self {
            Self::Delivered(MessageId(id)) => id,
            Self::FindFriend => 0,
        }
    }
}

#[derive(Row, Serialize)]
pub struct DeviceEvent {
    pub bracelet: String,
    pub place_id: u16,
    pub kind: &'static str,
    pub message_id: u32,
}

impl DeviceEvent {
    pub fn new(bracelet: BraceletId, station: BasestationId, kind: DeviceEventKind) -> Self {
        Self { bracelet: bracelet.to_string(), place_id: station.0, kind: kind.as_str(), message_id: kind.message_id() }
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
const MAX_BATCH: usize = 10_000;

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

    pub async fn visits(&self, bracelet: BraceletId) -> clickhouse::error::Result<Vec<Visit>> {
        let now = SystemTime::now();
        match self {
            Self::Simulated(history) => Ok(history.visits(bracelet, now)),
            Self::Clickhouse(clickhouse) => {
                let rows = clickhouse
                    .client
                    .query(
                        "SELECT toUnixTimestamp(heard_in) AS minute, argMax(place, loudness) AS place_id
                         FROM (
                             SELECT toStartOfMinute(at) AS heard_in, place_id AS place, avg(rssi) AS loudness
                             FROM sightings WHERE bracelet = ? GROUP BY heard_in, place
                         )
                         GROUP BY heard_in ORDER BY heard_in",
                    )
                    .bind(bracelet.to_string())
                    .fetch_all::<MinuteRow>()
                    .await?;
                Ok(visits(rows.into_iter().map(HeardMinute::from), now))
            }
        }
    }

    pub async fn paths(&self) -> clickhouse::error::Result<Vec<Path>> {
        match self {
            Self::Simulated(history) => Ok(history.paths()),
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
                                 FROM sightings GROUP BY bracelet, heard_in, place
                             )
                             GROUP BY bracelet, heard_in
                         )
                         GROUP BY bracelet ORDER BY bracelet",
                    )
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

    pub async fn history(&self, time: Range<SystemTime>) -> clickhouse::error::Result<Vec<BraceletVisits>> {
        let now = SystemTime::now();
        match self {
            Self::Simulated(history) => Ok(history.during(&time, now)),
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
                                 FROM sightings WHERE at >= toDateTime(?) AND at < toDateTime(?)
                                 GROUP BY bracelet, heard_in, place
                             )
                             GROUP BY bracelet, heard_in
                         )
                         GROUP BY bracelet ORDER BY bracelet",
                    )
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

    pub async fn quarter_hours(&self, stations: &[BasestationId]) -> clickhouse::error::Result<Vec<SystemTime>> {
        match self {
            Self::Simulated(history) => Ok(history.quarter_hours(stations, SystemTime::now())),
            Self::Clickhouse(clickhouse) => {
                let starts = clickhouse
                    .client
                    .query(
                        "SELECT DISTINCT toUnixTimestamp(toStartOfFifteenMinutes(at)) AS start
                         FROM sightings WHERE has(?, place_id) ORDER BY start",
                    )
                    .bind(stations.iter().map(|station| station.0).collect::<Vec<_>>())
                    .fetch_all::<u32>()
                    .await?;
                Ok(starts.into_iter().map(from_unix).collect())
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

async fn writer(client: Client, mut rx: mpsc::Receiver<Record>) {
    let mut buffer = Vec::with_capacity(MAX_BATCH);
    let mut tick = tokio::time::interval(FLUSH_EVERY);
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
