use std::time::SystemTime;

use evd_proto::v1::{Event, event};
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::analytics::Analytics;
use crate::config::AuthMode;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub events: broadcast::Sender<Event>,
    pub analytics: Analytics,
    pub auth: AuthMode,
}

impl AppState {
    pub fn new(db: SqlitePool, analytics: Analytics, auth: AuthMode) -> Self {
        let (events, _) = broadcast::channel(1024);
        Self { db, events, analytics, auth }
    }

    pub fn publish(&self, kind: event::Kind) {
        let event = Event { at: Some(SystemTime::now().into()), kind: Some(kind) };
        let _no_subscribers_is_fine = self.events.send(event);
    }
}
