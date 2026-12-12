use std::time::Duration;

use clickhouse::{Client, Row};
use serde::Serialize;
use tokio::sync::mpsc;

use crate::config::ClickhouseConfig;

#[derive(Row, Serialize)]
pub struct Sighting {
    pub bracelet: String,
    pub place_id: u16,
    pub rssi: i8,
    pub seq: u16,
    pub battery_pct: u8,
}

#[derive(Clone, Copy)]
pub enum DeviceEventKind {
    Delivered,
    ButtonPress,
    ButtonHold,
}

impl DeviceEventKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Delivered => "delivered",
            Self::ButtonPress => "button_press",
            Self::ButtonHold => "button_hold",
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
    pub fn new(bracelet: String, place_id: u16, kind: DeviceEventKind, message_id: u32) -> Self {
        Self { bracelet, place_id, kind: kind.as_str(), message_id }
    }
}

enum Record {
    Sighting(Sighting),
    DeviceEvent(DeviceEvent),
}

#[derive(Clone)]
pub struct Analytics(mpsc::Sender<Record>);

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
        tokio::spawn(writer(client, rx));
        Self(tx)
    }

    pub fn sighting(&self, row: Sighting) {
        self.record(Record::Sighting(row));
    }

    pub fn device_event(&self, row: DeviceEvent) {
        self.record(Record::DeviceEvent(row));
    }

    fn record(&self, record: Record) {
        if self.0.try_send(record).is_err() {
            tracing::warn!("analytics buffer full, dropping record");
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
    let (sightings, events): (Vec<_>, Vec<_>) = records.drain(..).partition(|r| matches!(r, Record::Sighting(_)));
    if !sightings.is_empty() {
        let mut insert = client.insert::<Sighting>("sightings").await?;
        for record in &sightings {
            if let Record::Sighting(row) = record {
                insert.write(row).await?;
            }
        }
        insert.end().await?;
    }
    if !events.is_empty() {
        let mut insert = client.insert::<DeviceEvent>("device_events").await?;
        for record in &events {
            if let Record::DeviceEvent(row) = record {
                insert.write(row).await?;
            }
        }
        insert.end().await?;
    }
    Ok(())
}
