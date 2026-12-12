use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use evd_proto::v1::{Event, PlaceStatus, event};
use evd_protocol::BasestationId;
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::analytics::Analytics;
use crate::apple::Apple;
use crate::config::AuthMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Online,
    Offline,
}

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub events: broadcast::Sender<Event>,
    pub analytics: Analytics,
    pub auth: AuthMode,
    pub apple: Apple,
    online: Arc<Mutex<HashSet<BasestationId>>>,
}

impl AppState {
    pub fn new(db: SqlitePool, analytics: Analytics, auth: AuthMode, apple: Apple) -> Self {
        let (events, _) = broadcast::channel(1024);
        Self { db, events, analytics, auth, apple, online: Arc::default() }
    }

    pub fn publish(&self, kind: event::Kind) {
        let event = Event { at: Some(SystemTime::now().into()), kind: Some(kind) };
        let _no_subscribers_is_fine = self.events.send(event);
    }

    pub fn set_presence(&self, station: BasestationId, presence: Presence) {
        let mut online = self.online.lock().unwrap_or_else(PoisonError::into_inner);
        match presence {
            Presence::Online => online.insert(station),
            Presence::Offline => online.remove(&station),
        };
        drop(online);
        self.publish(event::Kind::PlaceStatus(PlaceStatus {
            place_id: station.0.into(),
            online: presence == Presence::Online,
        }));
    }

    pub fn is_online(&self, station: BasestationId) -> bool {
        self.online.lock().unwrap_or_else(PoisonError::into_inner).contains(&station)
    }
}
